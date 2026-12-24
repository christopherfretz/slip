//! The openers of a translation unit that a change could turn, and whether
//! each has the same outcome in the reader's before image (`spec/verify.md`
//! §2.1 rule (2), WP-710).
//!
//! An opener is a conditional directive or an inclusion directive. Its place
//! is its file and offset in the after image and its number among the times
//! this translation unit reached that place. Nothing here judges what a group
//! or a file says: the outcomes agree or they do not.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::mem::{Discriminant, discriminant};
use std::sync::Arc;

use slip_kiln::inclusions::{InclusionOutcome, Inclusions, PpDef, PpEventKind};
use slip_kiln::kiln::pp::CondOutcome;
use slip_kiln::kiln::source::{FileId, SourceManager};
use slip_model::Digest;
use slip_model::hash::content_digest;
use slip_model::overlay::OverlaySpan;

/// The change between a reader's two images, as the walk of the after image
/// asks for it ([`crate::SkippedIncludePolicy::before`]).
pub trait BeforeImage: Sync {
    /// Where the change wrote in `file`, whose after image is `text`.
    fn edits(&self, file: &[u8], text: &str) -> Edits;

    /// Which of these openers of the after image had the same outcome in the
    /// before image, one answer for each; `false` where that is not known.
    /// Never asked without an opener.
    fn same(&self, asked: &[Opener]) -> Vec<bool>;
}

/// The edits of one file.
#[derive(Clone, Debug)]
pub enum Edits {
    /// These, ascending; none where the file is as it was.
    At(Arc<[OverlaySpan]>),
    /// It differs, and where is not known.
    Unknown,
}

impl Edits {
    /// Whether the file may differ.
    pub(crate) fn any(&self) -> bool {
        !matches!(self, Edits::At(spans) if spans.is_empty())
    }

    /// Whether an edit wrote in `lo..hi` of the after image, or removed text
    /// there or at `lo`.
    pub(crate) fn touch(&self, lo: u64, hi: u64) -> bool {
        match self {
            Edits::At(spans) => {
                spans.iter().any(|s| s.post_lo < hi && s.post_hi.max(s.post_lo + 1) > lo)
            }
            Edits::Unknown => true,
        }
    }

    /// Whether an edit may have written a directive in `text`.
    pub(crate) fn wrote_directive(&self, text: &str) -> bool {
        match self {
            Edits::At(spans) => spans.iter().any(|s| {
                let written = text.as_bytes().get(s.post_lo as usize..s.post_hi as usize);
                written.is_none_or(|written| written.contains(&b'#'))
            }),
            Edits::Unknown => true,
        }
    }
}

/// A reader that the change does not touch.
#[derive(Clone, Copy, Debug)]
pub struct Untouched;

impl BeforeImage for Untouched {
    fn edits(&self, _: &[u8], _: &str) -> Edits {
        Edits::At([].into())
    }

    fn same(&self, asked: &[Opener]) -> Vec<bool> {
        vec![true; asked.len()]
    }
}

/// What an opener did.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Outcome {
    /// A conditional's group.
    Group(CondOutcome),
    /// An inclusion, with the subject path of the file it names.
    Include(Discriminant<InclusionOutcome>, Option<Vec<u8>>),
}

/// One opener of a translation unit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opener {
    /// Subject path of the file holding it.
    pub file: Vec<u8>,
    /// Offset of its `#` in that file.
    pub offset: u64,
    /// The digest of the file's text.
    pub text: Digest,
    /// How often this translation unit reached the place before.
    nth: u32,
    outcome: Outcome,
}

/// An opener by its index in the record: a conditional or an inclusion row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Id {
    Cond(u32),
    Row(u32),
}

/// The subject path of a file of the image.
type Paths<'a> = &'a dyn Fn(FileId) -> Vec<u8>;

/// The conditionals and inclusion rows that read a definition the change
/// edited, each with those definitions, and whether an edit may have written a
/// directive in a file that was read.
pub(crate) fn asked(
    inc: &Inclusions,
    sm: &SourceManager,
    paths: Paths<'_>,
    before: &dyn BeforeImage,
) -> (HashMap<Id, Vec<u32>>, bool) {
    let mut files: HashMap<FileId, Edits> = HashMap::new();
    let mut edits = |file: FileId| {
        let known = files.entry(file);
        known.or_insert_with(|| before.edits(&paths(file), sm.text(file))).clone()
    };
    let stream = &inc.stream;
    let edited = |def: &PpDef| {
        // No edit reaches a `-D` or a macro of the front end.
        let written = def.file.filter(|_| !def.cmdline);
        let Some((file, lo)) = written.and(sm.offset_of(def.directive.0)) else { return false };
        let hi = sm.offset_of(def.directive.1).map_or(lo, |(_, hi)| hi);
        edits(file).touch(u64::from(lo), u64::from(hi.max(lo + 1)))
    };
    let edited: Vec<bool> = stream.defs.iter().map(edited).collect();
    let mut edited_of: HashMap<u32, Vec<u32>> = HashMap::new();
    for (def, _) in edited.iter().enumerate().filter(|&(_, &edited)| edited) {
        edited_of.entry(stream.defs[def].name).or_default().push(def as u32);
    }
    // `pop_macro` gives a definition back without a place: then any edited one
    // of the name may be the one.
    let edited_reads = |reads: &mut dyn Iterator<Item = u32>| -> Vec<u32> {
        let mut out = Vec::new();
        for id in reads {
            let Some(def) = stream.defs.get(id as usize) else { continue };
            if edited[id as usize] {
                out.push(id);
            } else if def.file.is_none() && !def.cmdline {
                out.extend(edited_of.get(&def.name).into_iter().flatten());
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    };
    let mut asked = HashMap::new();
    for event in &stream.events {
        let PpEventKind::Cond { cond, reads_lo, reads_hi, .. } = event.kind else { continue };
        let reads = stream.reads.get(reads_lo as usize..reads_hi as usize).unwrap_or_default();
        let read = edited_reads(&mut reads.iter().filter_map(|r| r.def));
        // `__LINE__` of a file whose lines the change may have moved.
        let moved = reads.iter().any(|r| r.state) && event.file.is_some_and(|f| edits(f).any());
        if !read.is_empty() || moved {
            asked.insert(Id::Cond(cond), read);
        }
    }
    for (&row, read) in &stream.inc_defs {
        let read = edited_reads(&mut read.iter().copied());
        if !read.is_empty() {
            asked.insert(Id::Row(row), read);
        }
    }
    let read_files = inc.main_file.into_iter().chain(inc.rows.iter().filter_map(|r| r.file));
    let read_files: HashSet<FileId> = read_files.collect();
    // `before` is asked for every file, so that it can place the openers.
    let mut wrote_directive = false;
    for file in read_files {
        wrote_directive |= edits(file).wrote_directive(sm.text(file));
    }
    (asked, wrote_directive)
}

/// Every opener at one of `places`, each time it was reached, in
/// preprocessing order. `None`: the order is not known.
fn at_places(
    inc: &Inclusions,
    sm: &SourceManager,
    paths: Paths<'_>,
    places: &BTreeMap<Vec<u8>, HashSet<u64>>,
) -> Option<Vec<(Id, Opener)>> {
    if inc.incomplete || inc.stream.unordered {
        return None;
    }
    // Two buffers of one file count as one, in either image.
    let mut files: HashMap<FileId, Option<(Vec<u8>, Digest)>> = HashMap::new();
    let mut reached: HashMap<(Vec<u8>, u64), u32> = HashMap::new();
    let mut out = Vec::new();
    for event in &inc.stream.events {
        let (id, outcome) = match event.kind {
            PpEventKind::Cond { cond, outcome, .. } => (Id::Cond(cond), Outcome::Group(outcome)),
            PpEventKind::Inc { row } => {
                let r = inc.rows.get(row as usize)?;
                (Id::Row(row), Outcome::Include(discriminant(&r.outcome), None))
            }
            _ => continue,
        };
        let Some((file, offset)) = sm.offset_of(event.at) else { continue };
        let known = files.entry(file).or_insert_with(|| {
            let path = paths(file);
            let text = |_: &_| content_digest(sm.text(file).as_bytes());
            let text = places.get(&path).map(text)?;
            Some((path, text))
        });
        let Some((path, text)) = known else { continue };
        let offset = u64::from(offset);
        if !places[path].contains(&offset) {
            continue;
        }
        let outcome = match (outcome, id) {
            (Outcome::Include(how, _), Id::Row(row)) => {
                Outcome::Include(how, inc.rows[row as usize].file.map(paths))
            }
            (group, _) => group,
        };
        let times = reached.entry((path.clone(), offset)).or_default();
        let nth = *times;
        *times += 1;
        out.push((id, Opener { file: path.clone(), offset, text: *text, nth, outcome }));
    }
    Some(out)
}

/// The openers `ids` of the after image as `before` is asked for them.
/// One that has no place, or whose number is not known, is missing.
pub(crate) fn decided(
    inc: &Inclusions,
    sm: &SourceManager,
    paths: Paths<'_>,
    ids: &HashSet<Id>,
) -> Vec<(Id, Opener)> {
    let mut places: BTreeMap<Vec<u8>, HashSet<u64>> = BTreeMap::new();
    for event in &inc.stream.events {
        let id = match event.kind {
            PpEventKind::Cond { cond, .. } => Id::Cond(cond),
            PpEventKind::Inc { row } => Id::Row(row),
            _ => continue,
        };
        if !ids.contains(&id) {
            continue;
        }
        let Some((file, offset)) = sm.offset_of(event.at) else { continue };
        let path = paths(file);
        if !path.is_empty() {
            places.entry(path).or_default().insert(u64::from(offset));
        }
    }
    let mut found = at_places(inc, sm, paths, &places).unwrap_or_default();
    found.retain(|(id, _)| ids.contains(id));
    found
}

/// For each of `asked`, openers of the after image with their offsets in the
/// before image, whether the before image (`inc`) reached the same place as
/// often before and had the same outcome there.
pub fn same_outcomes(
    inc: &Inclusions,
    sm: &SourceManager,
    paths: Paths<'_>,
    asked: &[Opener],
) -> Vec<bool> {
    let mut places: BTreeMap<Vec<u8>, HashSet<u64>> = BTreeMap::new();
    for opener in asked {
        places.entry(opener.file.clone()).or_default().insert(opener.offset);
    }
    let found = at_places(inc, sm, paths, &places).unwrap_or_default();
    let before: HashMap<_, _> =
        found.iter().map(|(_, o)| ((&o.file, o.offset, o.nth), &o.outcome)).collect();
    asked.iter().map(|o| before.get(&(&o.file, o.offset, o.nth)) == Some(&&o.outcome)).collect()
}

#[cfg(test)]
mod tests {
    use slip_kiln::kiln::pp::CondKind;

    use super::*;

    #[test]
    fn an_edit_touches_the_bytes_it_wrote_or_removed_text_at() {
        let span = |post_lo, post_hi| OverlaySpan { pre_lo: 0, pre_hi: 0, post_lo, post_hi };
        let written = Edits::At([span(4, 7)].into());
        let touched: Vec<u64> = (0..10).filter(|&i| written.touch(i, i + 1)).collect();
        assert_eq!(touched, [4, 5, 6]);
        assert!(written.touch(0, 10) && !written.touch(0, 4));
        let removed = Edits::At([span(4, 4)].into());
        let touched: Vec<u64> = (0..10).filter(|&i| removed.touch(i, i + 1)).collect();
        assert_eq!(touched, [4]);
        assert!(!Edits::At([].into()).touch(0, 10) && Edits::Unknown.touch(0, 1));
        assert!(written.any() && Edits::Unknown.any() && !Edits::At([].into()).any());
    }

    #[test]
    fn a_written_hash_may_be_a_directive() {
        let text = "ab\n#x cd";
        let wrote = |post_lo, post_hi| {
            let span = OverlaySpan { pre_lo: 0, pre_hi: 0, post_lo, post_hi };
            Edits::At([span].into()).wrote_directive(text)
        };
        assert!(wrote(0, 4) && wrote(3, 4) && !wrote(0, 3) && !wrote(4, 8));
        // Not a range of the text: nothing is known.
        assert!(wrote(7, 9));
        assert!(Edits::Unknown.wrote_directive("") && !Edits::At([].into()).wrote_directive("#"));
    }
    /// Parses `main.cpp` over `h.h`, for `f` with the record of its openers.
    fn parsed<T>(
        main: &str,
        header: &str,
        f: impl FnOnce(&Inclusions, &SourceManager, Paths<'_>) -> T,
    ) -> T {
        let files = [("h.h", header), ("one.h", ""), ("two.h", ""), ("main.cpp", main)];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let mut out = None;
        slip_kiln::snippet::parse_with(&snippet, &slip_kiln::snippet::Extra::default(), |p| {
            let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            out = Some(f(p.inclusions(), p.sm, &path));
        })
        .expect("the snippet parses");
        out.unwrap()
    }

    /// The openers of `h.h` in `after`, each with its line, the time it was
    /// reached and whether `before` has the same outcome there.
    fn compared(before: &str, after: &str, header: &str) -> Vec<(usize, u32, bool)> {
        let asked = parsed(after, header, |inc, sm, paths| {
            let ids = inc.stream.events.iter().filter_map(|e| match e.kind {
                PpEventKind::Cond { cond, kind: CondKind::If, .. } => Some(Id::Cond(cond)),
                PpEventKind::Inc { row } => Some(Id::Row(row)),
                _ => None,
            });
            let mut found = decided(inc, sm, paths, &ids.collect());
            found.retain(|(_, opener)| opener.file == b"h.h");
            found.into_iter().map(|(_, opener)| opener).collect::<Vec<_>>()
        });
        let same = parsed(before, header, |inc, sm, paths| same_outcomes(inc, sm, paths, &asked));
        let line = |o: &Opener| header[..o.offset as usize].matches('\n').count() + 1;
        asked.iter().zip(same).map(|(o, same)| (line(o), o.nth, same)).collect()
    }

    #[test]
    fn an_opener_is_compared_at_its_place_and_entry() {
        let header = "#if A\n#endif\n#include B\n";
        let main = |entries: &[(u32, &str)]| -> String {
            let entry = |(a, b): &(u32, &str)| {
                format!(
                    "#undef A\n#undef B\n#define A {a}\n#define B \"{b}.h\"\n#include \"h.h\"\n"
                )
            };
            entries.iter().map(entry).collect()
        };
        let before = main(&[(0, "one"), (1, "two")]);
        let same = |after: &[(u32, &str)]| compared(&before, &main(after), header);
        let row = |line, nth, same| (line, nth, same);
        assert_eq!(
            same(&[(0, "one"), (1, "two")]),
            [row(1, 0, true), row(3, 0, true), row(1, 1, true), row(3, 1, true)]
        );
        // The same outcomes in all, each at the other entry.
        assert_eq!(
            same(&[(1, "two"), (0, "one")]),
            [row(1, 0, false), row(3, 0, false), row(1, 1, false), row(3, 1, false)]
        );
        // Another file by the computed name alone.
        assert_eq!(
            same(&[(0, "two"), (1, "two")]),
            [row(1, 0, true), row(3, 0, false), row(1, 1, true), row(3, 1, true)]
        );
        // One entry more than the before image has.
        assert_eq!(
            same(&[(0, "one"), (1, "two"), (1, "two")])[4..],
            [row(1, 2, false), row(3, 2, false)]
        );
    }
}
