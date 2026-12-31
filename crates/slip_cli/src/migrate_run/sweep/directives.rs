//! A diagnostic in a written using-directive belongs to the directive,
//! independently of whether the planner proposed a spelling at that name.
use super::*;
use crate::verify_diagnostics::{Diagnostics, Kind, UnitEvidence};
use slip_model::migrate::MigrateRule;
use slip_reduce::ladder::{Piece, Proposal};

/// The new name alone, and the old one with the new one after it.
type Both = [Vec<u8>; 2];

#[derive(Clone, Eq, PartialEq, Ord, PartialOrd)]
pub(super) struct Choice {
    key: Digest,
    /// What the records of the reader give for it.
    text: Vec<u8>,
    later: Option<(String, Vec<u8>)>,
    /// None where the reader has not opened the new name before the directive: it can read
    /// neither.
    both: Option<Both>,
}

/// The texts for a directive that its readers do not all read, in the order in which they
/// are judged (WP-1045): the new name, the old one and the new one, then what each reader's
/// own records give. The judge takes the first that every reader of the file accepts.
fn forms(choices: &BTreeSet<Choice>) -> Vec<&Vec<u8>> {
    let of = |n: usize| choices.iter().filter_map(move |c| c.both.as_ref().map(|both| &both[n]));
    let mut out = Vec::new();
    for text in of(0).chain(of(1)).chain(choices.iter().map(|c| &c.text)) {
        if !out.contains(&text) {
            out.push(text);
        }
    }
    out
}

fn replacement(
    unit: &UnitEvidence,
    path: &[u8],
    point: u64,
    rule: &MigrateRule,
    old: &[Vec<u8>],
) -> Option<(Vec<u8>, Option<Both>)> {
    let tail = old.strip_prefix(rule.from.as_slice())?;
    let new: Vec<_> = rule.to.iter().chain(tail).cloned().collect();
    let [old, new] = [old, &new].map(MigrateRule::format_path);
    let opened = |name: &String| {
        unit.openings.get(name).is_some_and(|(file, at)| file != path || *at < point)
    };
    let one = format!("::{new}").into_bytes();
    let two = format!("::{old}; using namespace ::{new}").into_bytes();
    let text = match (opened(&old), opened(&new)) {
        (true, true) => two.clone(),
        (true, false) => format!("::{old}").into_bytes(),
        (false, true) => one.clone(),
        (false, false) => return None,
    };
    Some((text, opened(&new).then_some([one, two])))
}

impl Projection {
    pub(super) fn directive_diagnostics(
        &mut self,
        cx: Context<'_>,
        verdict: &publication::Verdict,
        overlay: &Overlay,
        evidence: &Diagnostics,
        judged: bool,
    ) {
        // The search without the judged control has one text for a directive or none.
        let several = |n: usize| judged || n == 1;
        self.nominations.clear();
        self.survey.directive_sites.clear();
        let mut readers = BTreeMap::new();
        for &id in verdict.rejected.keys() {
            let Some(unit) = evidence.get(&id).filter(|u| !u.cut_short) else {
                continue;
            };
            for diagnostic in &unit.diagnostics {
                for point in &diagnostic.sites {
                    if !matches!(point.kind, Kind::Caret | Kind::Subject) {
                        continue;
                    }
                    let path = &point.file.path;
                    let Some(rows) = cx.table.directives.get(path) else {
                        continue;
                    };
                    let offset = u64::from(point.lo);
                    let image = overlay.find(path).map(|i| &overlay.files[i]);
                    let mut pre = offset;
                    if let Some(file) = image {
                        if point.file.content != file.post.content
                            || point.file.size != file.post.size
                        {
                            continue;
                        }
                        let i = file.spans.partition_point(|s| s.post_hi <= offset);
                        // Existing writes are ordinary ladder sites. Never
                        // manufacture a second claim inside such a write.
                        if file.spans.get(i).is_some_and(|s| s.post_lo <= offset) {
                            continue;
                        }
                        if i > 0 {
                            let prev = &file.spans[i - 1];
                            pre = prev.pre_hi + (offset - prev.post_hi);
                        }
                    }
                    let Some((&(lo, hi), owners)) = rows.range(..=(pre, u64::MAX)).next_back()
                    else {
                        continue;
                    };
                    // Readers that find two namespaces by the name have a key each.
                    let &(a, b, ..) = owners.first().unwrap();
                    if pre >= hi
                        || !several(owners.len())
                        || owners.iter().any(|o| (o.0, o.1) != (a, b))
                    {
                        continue;
                    }
                    let at = site(path, a, b);
                    if matches!(&at,Site::Range(r) if self.ladders.nominations.contains_key(r))
                        || self.ladders.sites.get(&at).is_some_and(|l| {
                            l.number() != 0 || l.unit.is_some() || l.rungs().len() > 1
                        })
                    {
                        continue;
                    }
                    if image.is_some_and(|file| file.kept_post_range(lo, hi).is_none()) {
                        continue;
                    }
                    let names = self.survey.directives.get(&(path.clone(), lo));
                    let Some(names) = names.filter(|names| several(names.len())) else {
                        continue;
                    };
                    let mut choices = BTreeSet::new();
                    for old in names {
                        let Some((text, both)) = replacement(unit, path, offset, cx.rule, old)
                        else {
                            continue;
                        };
                        let name = MigrateRule::format_path(old);
                        for &(.., key, guard) in owners {
                            let later = guard
                                .then(|| {
                                    let (file, first) = unit.openings.get(&name)?;
                                    if file != path || *first <= offset {
                                        return None;
                                    }
                                    let suffix =
                                        slip_refactor::relocate::requalify::guarded_nomination(
                                            old,
                                        )?;
                                    Some((name.clone(), suffix))
                                })
                                .flatten();
                            let (text, both) = (text.clone(), both.clone());
                            choices.insert(Choice { key, text, later, both });
                        }
                    }
                    if choices.is_empty() {
                        continue;
                    }
                    self.survey.directive_sites.insert((path.clone(), offset), at.clone());
                    self.nominations.entry(at.clone()).or_default().extend(choices);
                    readers.entry(at).or_insert(id);
                }
            }
        }
        self.offer_nominations(&readers, judged);
    }

    fn offer_nominations(&mut self, readers: &BTreeMap<Site, Digest>, judged: bool) {
        for (at, choices) in &self.nominations {
            let Site::Range(r) = at else {
                continue;
            };
            if !judged && choices.len() != 1 {
                let mut offers = Proposals::default();
                offers.observe(at.clone(), &[], Reason::None);
                self.ladders
                    .sites
                    .extend(offers.reduce(|_, _| Base { rank: 0, start: true }).sites);
                continue;
            }
            let mut texts: Vec<_> = if judged {
                forms(choices).into_iter().cloned().collect()
            } else {
                choices.iter().map(|c| c.text.clone()).collect()
            };
            // The empty opening is for the one reader form that it completes.
            if let (1, Some(Choice { key, text, later: Some((name, suffix)), .. })) =
                (choices.len(), choices.first())
            {
                let mut guarded = text.clone();
                guarded.extend_from_slice(b"; ");
                guarded.extend(suffix);
                texts.retain(|other| other != text);
                texts.splice(0..0, [text.clone(), guarded]);
                self.guards.insert(at.clone(), (*key, name.clone()));
            }
            let rungs = (1..).zip(texts);
            let rungs = rungs.map(|(n, text)| (n, Rung::replace(vec![Piece::Literal(text)])));
            let keys: BTreeSet<_> = choices.iter().map(|c| c.key).collect();
            let mut offers = Proposals::default();
            offers.add(Proposal {
                site: at.clone(),
                rungs: rungs.collect(),
                subjects: keys.into_iter().collect(),
                unit: vec![],
            });
            self.ladders.nominations.insert(r.clone(), readers[at]);
            self.ladders.sites.extend(offers.reduce(|_, _| Base { rank: 0, start: true }).sites);
        }
    }

    pub(super) fn step_nomination(
        &mut self,
        at: &Site,
        number: usize,
        limit: bool,
        context: Option<Context<'_>>,
    ) -> bool {
        if number == 0 {
            return !limit
                && self.nominations.get(at).is_some_and(|choices| choices.len() == 1)
                && self.ladders.advance(at);
        }
        if !matches!(at, Site::Range(r) if self.ladders.nominations.contains_key(r)) {
            if !limit
                && self.ladders.sites[at].unit.is_none()
                && let Some(pair) = self.splits.get(at).filter(|p| p.len() == 1)
                && let Some(cx) = context
                && let Some(slot) = pair.first().unwrap().try_pair(at, &mut self.ladders, cx.rule)
            {
                self.paired.insert(slot);
                self.ladders.undo(at);
                return true;
            }
            return false;
        }
        // The visible part parsed, but R1 proved a dropped view.
        // Only now may an empty opening precede a later part.
        if !limit
            && number == 1
            && self.guards.contains_key(at)
            && self.splits.get(at).is_some_and(|p| p.len() == 1)
            && self.ladders.advance(at)
        {
            self.paired.insert(at.clone());
        } else {
            self.ladders.undo(at);
        }
        true
    }

    pub(super) fn live_guards(&self) -> Vec<Value> {
        self.guards
            .iter()
            .filter_map(|(at, (directive, name))| {
                let ladder = self.ladders.sites.get(at)?;
                if ladder.number() != 2 {
                    return None;
                }
                let (file, lo, _, _) = coordinates(at);
                Some(json_obj(vec![
                    ("file", Value::Str(String::from_utf8_lossy(file).into_owned())),
                    ("lo", json_u64(lo)),
                    ("directive", Value::Str(directive.to_string())),
                    ("namespace", Value::Str(name.clone())),
                ]))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WP-1045: the new name of any reader comes before the pair of any, both before what the
    /// records of one reader give, and no text is offered twice.
    #[test]
    fn the_forms_of_a_directive_are_the_new_name_then_the_pair_then_each_readers_own() {
        let choice = |key: u8, text: &str, both: Option<[&str; 2]>| Choice {
            key: Digest([key; 32]),
            text: text.into(),
            later: None,
            both: both.map(|both| both.map(Vec::from)),
        };
        let choices = BTreeSet::from([
            choice(1, "::old::a", None),
            choice(2, "pair a", Some(["::new::a", "pair a"])),
            choice(3, "::new::b", Some(["::new::b", "pair b"])),
        ]);
        let texts: Vec<_> =
            forms(&choices).into_iter().map(|t| str::from_utf8(t).unwrap()).collect();
        assert_eq!(texts, ["::new::a", "::new::b", "pair a", "pair b", "::old::a"]);
    }
}
