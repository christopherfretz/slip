//! Bind a Kiln post-image using-declaration to the exact applied slot.
//! Co-located literal insertions share an overlay span in edit-set order.
use super::{BTreeSet, Digest, EditSet, Insertion, Overlay, Site, Trials, Value, json_obj};
use slip_digest::records::Import as Observed;
use slip_exec::store::Store;
use slip_model::edits::Piece;

fn landing(
    store: &Store,
    set: &EditSet,
    image: &Overlay,
    slot: &Insertion,
    literal: &[u8],
) -> Option<std::ops::Range<u64>> {
    let file = &image.files[image.find(&slot.path)?];
    let span = file.spans.iter().find(|s| s.pre_lo == slot.at && s.pre_hi == slot.at)?;
    let edit = set.insertions.edits.iter().find(|edit| {
        edit.at == slot.at
            && edit.side == slot.side
            && edit.rank == slot.rank
            && set.files[edit.file as usize].path == slot.path
    })?;
    let [Piece::Literal(bytes)] = edit.pieces.as_slice() else { return None };
    if bytes != literal {
        return None;
    }
    // Apply may add inter-slot white space. Require one exact landing
    // of this literal inside the insertion span, including at a shared cut.
    let post = store.read_blob(&file.post.content).ok()??;
    let run = post.get(span.post_lo as usize..span.post_hi as usize)?;
    unique_range(run, bytes, span.post_lo)
}

fn unique_range(run: &[u8], bytes: &[u8], base: u64) -> Option<std::ops::Range<u64>> {
    let mut hits = run.windows(bytes.len()).enumerate().filter(|(_, s)| *s == bytes);
    let start = base + hits.next()?.0 as u64;
    hits.next().is_none().then_some(start..start + bytes.len() as u64)
}

impl Trials {
    pub fn read_imports(
        &mut self,
        store: &Store,
        set: &EditSet,
        image: &Overlay,
        rows: &BTreeSet<Observed>,
    ) {
        self.observed.clear();
        for site in self.applied(set).collect::<Vec<_>>() {
            let Site::Insert(slot) = &site else { continue };
            let Some(range) = landing(store, set, image, slot, &self.created[&site].literal) else {
                continue;
            };
            let mut matched =
                rows.iter().filter(|r| r.path == slot.path && range.contains(&r.offset));
            let Some(mut row) = matched.next().cloned() else { continue };
            if !matched.all(|r| {
                row.shadows.extend(&r.shadows);
                r.offset == row.offset && r.declaration == row.declaration
            }) || !self.created[&site]
                .targets
                .iter()
                .all(|wanted| row.shadows.iter().any(|(_, target)| target == wanted))
            {
                continue;
            }
            self.observed.insert(site.clone(), row);
            let keys = Value::Array(
                self.keys(&site).into_iter().map(|k| Value::Str(k.to_string())).collect(),
            );
            let shadows = self.shadows(&site);
            for &index in &self.attempts[&site] {
                let Value::Object(fields) = &mut self.records[index] else { continue };
                fields.retain(|(name, _)| name != "created" && name != "shadows");
                fields.push(("created".into(), keys.clone()));
                fields.push(("shadows".into(), shadows.clone()));
            }
        }
    }

    pub fn missing_imports<'a>(&'a self, set: &'a EditSet) -> impl Iterator<Item = Site> + 'a {
        self.applied(set).filter(|s| !self.observed.contains_key(s))
    }

    pub(super) fn keys(&self, site: &Site) -> Vec<Digest> {
        let Some(row) = self.observed.get(site) else {
            return self.created[site].provisional.to_vec();
        };
        std::iter::once(row.declaration).chain(row.shadows.iter().map(|&(k, _)| k)).collect()
    }

    pub(super) fn shadows(&self, site: &Site) -> Value {
        let rows =
            self.observed.get(site).into_iter().flat_map(|r| &r.shadows).map(|&(key, target)| {
                json_obj(vec![
                    ("key", Value::Str(key.to_string())),
                    ("target", Value::Str(target.to_string())),
                    ("widening", Value::Bool(!self.created[site].targets.contains(&target))),
                ])
            });
        Value::Array(rows.collect())
    }

    pub fn widening(&self, set: &EditSet) -> BTreeSet<(Digest, Digest, Digest)> {
        let mut rows = BTreeSet::new();
        for site in self.applied(set) {
            if let Some(r) = self.observed.get(&site) {
                for &(key, target) in &r.shadows {
                    if !self.created[&site].targets.contains(&target) {
                        rows.insert((r.declaration, key, target));
                    }
                }
            }
        }
        rows
    }
}

#[test]
fn wp516_only_the_exact_import_within_a_shared_insertion_is_eligible() {
    let run = b" using ::a::f;  using ::a::g; ";
    let wanted = b" using ::a::g; ";
    assert_eq!(unique_range(run, wanted, 50), Some(65..80));
    assert_eq!(unique_range(run, b" using ::b::g; ", 50), None);
    assert_eq!(unique_range(&[run.as_slice(), wanted].concat(), wanted, 50), None);
}
