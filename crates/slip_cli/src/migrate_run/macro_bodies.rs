//! WP-773: the owned macro bodies of the published image that still name the
//! migration root (`spec/landed/harness/WP-773.md`). A report: no gate reads it.
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::os::unix::ffi::OsStrExt as _;
use std::path::Path;

use slip_exec::store::Store;
use slip_model::Digest;
use slip_model::migrate::{BlockDecision, BlockDisposition, MigrateRule};
use slip_model::overlay::{Overlay, OverlayFile};
use slip_reduce::fold::FoldOutput;
use slip_reduce::macro_bodies::{MacroBodies, Names, RootBody};
use slip_refactor::relocate::names_root;

use super::{Value, json_obj, json_u64};

/// How many staying entities a row names.
const ENTITIES: usize = 4;

/// Why a body that some command expands kept the name.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Why {
    /// It names entities that stay. Their names, and how many there are.
    Stays(Vec<String>, usize),
    /// It opens the root, and everything in the opening stays.
    OpeningStays,
    NoReason,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Row {
    file: String,
    /// In the published image.
    line: Option<u64>,
    name: String,
    possibly: bool,
    /// Absent if no command expands it.
    expanded: Option<(u64, Why)>,
}

/// The rows of a run which published an image.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Published {
    rows: Vec<Row>,
    /// The bodies that spell the name for something else.
    other: Vec<Row>,
    skipped: u64,
    skipped_with_name: u64,
}

pub(super) struct Report {
    root: String,
    /// How many bodies of the sources name the root, or possibly do.
    bodies: usize,
    published: Option<Published>,
}

/// What the run ended with.
pub(super) struct Ended<'a> {
    pub(super) store: &'a Store,
    pub(super) rule: &'a MigrateRule,
    pub(super) fold: Option<&'a FoldOutput>,
    /// Whether the fold read the sources, and not the image of an earlier pass.
    pub(super) of_the_sources: bool,
    /// Absent if nothing is published.
    pub(super) overlay: Option<&'a Overlay>,
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The image's text of each file that a row asks for.
#[derive(Default)]
struct Images(BTreeMap<Vec<u8>, Option<Vec<u8>>>);

impl Images {
    fn of(&mut self, store: &Store, path: &[u8], edited: Option<&OverlayFile>) -> Option<&[u8]> {
        let read = || match edited {
            Some(f) => store.read_blob(&f.post.content).ok().flatten(),
            None => fs::read(Path::new(OsStr::from_bytes(path))).ok(),
        };
        self.0.entry(path.to_vec()).or_insert_with(read).as_deref()
    }
}

/// Whether the published text of the definition at `lo..hi` names the root: a token
/// that no edit replaced, or a name that an edit wrote.
fn names(
    body: &RootBody,
    (lo, hi): (u64, u64),
    edited: Option<&OverlayFile>,
    image: Option<&[u8]>,
    from: &[Vec<u8>],
) -> Option<Names> {
    let kept = |&(lo, hi): &(u64, u64)| edited.is_none_or(|f| f.kept_post_range(lo, hi).is_some());
    let kept = body.tokens.keys().filter(|at| kept(at)).map(|at| body.names(*at)).max();
    let spans = edited.into_iter().flat_map(|f| &f.spans);
    let wrote = spans.filter(|s| lo <= s.pre_lo && s.pre_hi <= hi).any(|s| {
        let range = usize::try_from(s.post_lo).ok().zip(usize::try_from(s.post_hi).ok());
        let written = image.zip(range).and_then(|(image, (lo, hi))| image.get(lo..hi));
        written.and_then(|w| std::str::from_utf8(w).ok()).is_some_and(|w| names_root(w, from))
    });
    if wrote { Some(Names::Root) } else { kept }
}

impl Ended<'_> {
    fn why(&self, body: &RootBody) -> Why {
        if let Some(fold) = self.fold {
            let stays = |key: &&Digest| fold.stayer_units.binary_search(key).is_ok();
            let stays: Vec<_> = body.referents.iter().filter(stays).collect();
            if !stays.is_empty() {
                let known = fold.stay_why.iter().filter(|w| !w.name.is_empty());
                let mut known: Vec<_> = known
                    .filter(|w| stays.binary_search(&&w.key).is_ok())
                    .map(|w| w.name.clone())
                    .collect();
                known.sort_unstable();
                known.dedup();
                known.truncate(ENTITIES);
                return Why::Stays(known, stays.len());
            }
        }
        let blocks = || {
            let fold = self.fold.filter(|_| self.of_the_sources)?;
            let block = |(file, at): &(Vec<u8>, u64)| fold.file_parts.get(file)?.block(*at);
            Some(body.openings.iter().filter_map(block))
        };
        let stays = |b: &BlockDecision| b.disposition == BlockDisposition::AllStayers;
        if blocks().into_iter().flatten().any(stays) {
            return Why::OpeningStays;
        }
        Why::NoReason
    }
}

impl Report {
    pub(super) fn new(bodies: &MacroBodies, ended: &Ended<'_>) -> Self {
        let root = MigrateRule::format_path(&ended.rule.from);
        let of_the_root = |b: &&RootBody| b.tokens.keys().any(|at| b.names(*at) != Names::Other);
        let bodies_read = bodies.bodies.values().filter(of_the_root).count();
        let Some(overlay) = ended.overlay else {
            return Report { root, bodies: bodies_read, published: None };
        };
        let mut images = Images::default();
        let (mut rows, mut other) = (Vec::new(), Vec::new());
        for ((file, lo, hi, name), body) in &bodies.bodies {
            let edited = overlay.find(file).map(|i| &overlay.files[i]);
            let image = images.of(ended.store, file, edited);
            let Some(names) = names(body, (*lo, *hi), edited, image, &ended.rule.from) else {
                continue;
            };
            let at = edited.map_or(Some(*lo), |f| Some(f.kept_post_range(*lo, lo + 1)?.0));
            let before =
                image.zip(at).and_then(|(image, at)| image.get(..usize::try_from(at).ok()?));
            let row = Row {
                file: text(file),
                line: before.map(|b| b.split(|&c| c == b'\n').count() as u64),
                name: text(name),
                possibly: names == Names::Possibly,
                expanded: (body.commands > 0).then(|| (body.commands, ended.why(body))),
            };
            if names == Names::Other { other.push(row) } else { rows.push(row) }
        }
        let leaf = ended.rule.from.last().map_or(&[][..], Vec::as_slice);
        let (skipped, skipped_with_name) = bodies.skipped_groups(leaf);
        let published = Some(Published { rows, other, skipped, skipped_with_name });
        Report { root, bodies: bodies_read, published }
    }

    pub(super) fn json(&self) -> Value {
        let Some(p) = &self.published else {
            return json_obj(vec![
                ("root", Value::Str(self.root.clone())),
                ("published", Value::Bool(false)),
            ]);
        };
        let count = |possibly: bool, unexpanded: bool| {
            let rows = p.rows.iter().filter(|r| r.possibly == possibly);
            json_u64(rows.filter(|r| !unexpanded || r.expanded.is_none()).count() as u64)
        };
        let place = |r: &Row| {
            vec![
                ("file", Value::Str(r.file.clone())),
                ("line", r.line.map_or(Value::Null, json_u64)),
                ("name", Value::Str(r.name.clone())),
            ]
        };
        let rows = p.rows.iter().map(|r| {
            let mut fields = place(r);
            let (commands, why) = match &r.expanded {
                None => (0, Value::Null),
                Some((n, Why::Stays(names, all))) => {
                    let names = names.iter().cloned().map(Value::Str).collect();
                    let fields = vec![
                        ("kind", Value::Str("entity_stays".into())),
                        ("entities", Value::Array(names)),
                        ("count", json_u64(*all as u64)),
                    ];
                    (*n, json_obj(fields))
                }
                Some((n, Why::OpeningStays)) => {
                    (*n, json_obj(vec![("kind", Value::Str("opening_stays".into()))]))
                }
                Some((n, Why::NoReason)) => {
                    (*n, json_obj(vec![("kind", Value::Str("no_reason_recorded".into()))]))
                }
            };
            fields.extend([
                ("possibly", Value::Bool(r.possibly)),
                ("expanded_by", json_u64(commands)),
                ("kept", why),
            ]);
            json_obj(fields)
        });
        json_obj(vec![
            ("root", Value::Str(self.root.clone())),
            ("published", Value::Bool(true)),
            ("count", count(false, false)),
            ("not_expanded", count(false, true)),
            ("possibly", count(true, false)),
            ("possibly_not_expanded", count(true, true)),
            ("rows", Value::Array(rows.collect())),
            ("other_names", Value::Array(p.other.iter().map(|r| json_obj(place(r))).collect())),
            ("skipped_groups", json_u64(p.skipped)),
            ("skipped_groups_with_name", json_u64(p.skipped_with_name)),
        ])
    }

    pub(super) fn text(&self, out: &mut dyn Write) {
        let root = &self.root;
        let Some(p) = &self.published else {
            if self.bodies > 0 {
                let _ = writeln!(out, "owned macro bodies that name {root}: nothing was published");
            }
            return;
        };
        let count = |possibly: bool| {
            let rows = || p.rows.iter().filter(|r| r.possibly == possibly);
            (rows().count(), rows().filter(|r| r.expanded.is_none()).count())
        };
        if !p.rows.is_empty() {
            let ((sure, idle), (possibly, idle_possibly)) = (count(false), count(true));
            let _ = write!(
                out,
                "{sure} owned macro bodies still name {root}; {idle} of them no command expanded"
            );
            if possibly > 0 {
                let _ = write!(
                    out,
                    "; {possibly} more possibly name it; {idle_possibly} of them no command expanded"
                );
            }
            let _ = writeln!(out);
        }
        for r in &p.rows {
            let line = r.line.map_or_else(|| "?".to_owned(), |l| l.to_string());
            let possibly = if r.possibly { " (possibly)" } else { "" };
            let how = match &r.expanded {
                None => "expanded by no command".to_owned(),
                Some((n, why)) => {
                    let why = match why {
                        Why::Stays(names, all) if names.is_empty() => {
                            format!("the entity stays ({all})")
                        }
                        Why::Stays(names, all) => {
                            let more = all.saturating_sub(names.len());
                            let more =
                                if more > 0 { format!(" and {more} more") } else { String::new() };
                            format!("the entity stays: {}{more}", names.join(", "))
                        }
                        Why::OpeningStays => "everything that it opens stays".to_owned(),
                        Why::NoReason => "not edited, no reason recorded".to_owned(),
                    };
                    format!("expanded by {n} commands, {why}")
                }
            };
            let _ = writeln!(out, "{}:{line} {}{possibly}: {how}", r.file, r.name);
        }
        if p.skipped_with_name > 0 {
            let _ = writeln!(
                out,
                "not seen: {} of {} #if groups that every command skips hold a define and the name {}",
                p.skipped_with_name,
                p.skipped,
                root.rsplit("::").next().unwrap_or(root),
            );
        }
    }
}
