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
use slip_kiln::kiln::source::{FileId, Loc, SourceManager};
use slip_kiln::scan::{Directive, directives};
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
    At { spans: Arc<[OverlaySpan]>, directives: DirectiveEdits },
    /// It differs, and where is not known.
    Unknown,
}

/// What the edits of a file do to its directives ([`directive_edits`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DirectiveEdits {
    /// The file no longer has the directives it had.
    pub changed: bool,
    /// An edit wrote a directive.
    pub wrote: bool,
}

impl Edits {
    /// Whether the file may differ.
    pub(crate) fn any(&self) -> bool {
        !matches!(self, Edits::At { spans, .. } if spans.is_empty())
    }

    /// The file is as it was.
    #[must_use]
    pub fn none() -> Edits {
        Edits::At { spans: Arc::from([]), directives: DirectiveEdits::default() }
    }

    /// Whether an edit wrote in `lo..hi` of the after image, or removed text
    /// there or at one of its two ends.
    pub(crate) fn touch(&self, lo: u64, hi: u64) -> bool {
        match self {
            Edits::At { spans, .. } => spans.iter().any(|s| {
                let removed = s.pre_lo < s.pre_hi && (lo..=hi).contains(&s.post_lo);
                removed || s.post_lo < hi && s.post_hi > lo
            }),
            Edits::Unknown => true,
        }
    }

    fn directives(&self) -> DirectiveEdits {
        match self {
            Edits::At { directives, .. } => *directives,
            Edits::Unknown => DirectiveEdits { changed: true, wrote: true },
        }
    }
}

/// What the edits `spans` do to the directives of a file, by the front end's
/// raw tokens of its two texts ([`directives`]). Two lists that say the same
/// are no change, the text after the name of a `#define` apart, and neither
/// is a literal `#include` that an edit wrote.
#[must_use]
pub fn directive_edits(pre: &[u8], post: &[u8], spans: &[OverlaySpan]) -> DirectiveEdits {
    let mut out = DirectiveEdits::default();
    for trigraphs in [false, true] {
        let (Some(before), Some(after)) = (directives(pre, trigraphs), directives(post, trigraphs))
        else {
            return DirectiveEdits { changed: true, wrote: true };
        };
        let written = |d: &Directive| {
            let lo = d.lo as u64;
            spans.iter().any(|s| (s.post_lo..s.post_hi).contains(&lo))
        };
        out.wrote |= after.iter().any(written);
        let mut before = before.iter().peekable();
        for d in &after {
            if before.next_if(|old| d.like(old)).is_none() {
                out.changed |= !(d.literal_include && written(d));
            }
        }
        out.changed |= before.next().is_some();
    }
    out
}

/// A reader that the change does not touch.
#[derive(Clone, Copy, Debug)]
pub struct Untouched;

impl BeforeImage for Untouched {
    fn edits(&self, _: &[u8], _: &str) -> Edits {
        Edits::none()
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
    /// When another outcome counts.
    asked: Asked,
}

impl Opener {
    /// Whether an answer is wanted even where the before image did not reach
    /// the opener.
    #[must_use]
    pub fn must_match(&self) -> bool {
        self.asked == Asked::Always
    }
}

/// Why an opener is compared, and with it when it has turned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Asked {
    /// It read what the change edited: unless the before image has the same
    /// outcome.
    Always,
    /// The change may have taken away or written what decides it: if the
    /// before image has another outcome. Where that never reached it, an
    /// earlier directive decides.
    IfReached,
    /// The same, if owned text of the before image defines or undefines one
    /// of these names, which it read.
    IfOwned(Vec<Box<str>>),
}

/// An opener by its index in the record: a conditional or an inclusion row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Id {
    Cond(u32),
    Row(u32),
}

/// The subject path of a file of the image.
type Paths<'a> = &'a dyn Fn(FileId) -> Vec<u8>;

/// The openers to compare, by [`asked`].
pub(crate) struct AskedFor {
    /// Those that read a definition the change edited, with it.
    pub read: HashMap<Id, Vec<u32>>,
    /// Those that a directive decides which the change may have taken away or
    /// written.
    pub others: HashMap<Id, Asked>,
    /// An edit may have written a directive in a file that was read.
    pub wrote_directive: bool,
}

/// The conditionals and computed inclusion rows that the change could turn.
pub(crate) fn asked(
    inc: &Inclusions,
    sm: &SourceManager,
    paths: Paths<'_>,
    before: &dyn BeforeImage,
    owned: &mut dyn FnMut(FileId) -> bool,
) -> AskedFor {
    let mut files: HashMap<FileId, Edits> = HashMap::new();
    let read_files = inc.main_file.into_iter().chain(inc.rows.iter().filter_map(|r| r.file));
    // Each is asked for, so that `before` can place the openers.
    for file in read_files {
        files.entry(file).or_insert_with(|| before.edits(&paths(file), sm.text(file)));
    }
    let wrote_directive = files.values().any(|edits| edits.directives().wrote);
    let any = files.values().any(Edits::any);
    let touched = |lo: Loc, hi: Loc| {
        let Some((file, lo)) = sm.offset_of(lo) else { return false };
        let hi = sm.offset_of(hi).map_or(lo, |(_, hi)| hi);
        files.get(&file).is_some_and(|e| e.touch(u64::from(lo), u64::from(hi.max(lo + 1))))
    };
    let stream = &inc.stream;
    // No edit reaches a `-D` or a macro of the front end.
    let edited =
        |d: &PpDef| d.file.is_some() && !d.cmdline && touched(d.directive.0, d.directive.1);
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
    let mut read = HashMap::new();
    for event in &stream.events {
        let PpEventKind::Cond { cond, reads_lo, reads_hi, .. } = event.kind else { continue };
        let reads = stream.reads.get(reads_lo as usize..reads_hi as usize).unwrap_or_default();
        let defs = edited_reads(&mut reads.iter().filter_map(|r| r.def));
        // `__LINE__` and `__COUNTER__` follow what stands before.
        if !defs.is_empty() || any && reads.iter().any(|r| r.state) {
            read.insert(Id::Cond(cond), defs);
        }
    }
    for (&row, defs) in &stream.inc_defs {
        let defs = edited_reads(&mut defs.iter().copied());
        if !defs.is_empty() {
            read.insert(Id::Row(row), defs);
        }
    }
    let changed = files.values().any(|edits| edits.directives().changed);
    let others = if changed || wrote_directive {
        by_directives(inc, changed, &read, &touched, owned)
    } else {
        HashMap::new()
    };
    AskedFor { read, others, wrote_directive }
}

/// [`AskedFor::others`]: the openers, those of `read` apart, that a directive
/// decides which the change may have taken away (`changed`) or written
/// (`touched` says where).
fn by_directives(
    inc: &Inclusions,
    changed: bool,
    read: &HashMap<Id, Vec<u32>>,
    touched: &dyn Fn(Loc, Loc) -> bool,
    owned: &mut dyn FnMut(FileId) -> bool,
) -> HashMap<Id, Asked> {
    let stream = &inc.stream;
    let mut others = HashMap::new();
    // Whether an event stands in a file that a written `#include` brought
    // in, and the names that this owned text or a written directive says.
    let mut brought = Vec::with_capacity(stream.events.len());
    let (mut depth, mut entering) = (0u32, false);
    let (mut written, mut said) = (HashSet::new(), HashSet::new());
    for event in &stream.events {
        let name = match event.kind {
            PpEventKind::Enter => {
                depth += u32::from(depth > 0 || entering);
                None
            }
            PpEventKind::Leave => {
                depth = depth.saturating_sub(1);
                None
            }
            PpEventKind::Define { def } => stream.defs.get(def as usize).map(|d| d.name),
            PpEventKind::Undef { name, .. } | PpEventKind::Stack { name } => Some(name),
            _ => None,
        };
        let here = touched(event.at, event.at);
        entering = here && matches!(event.kind, PpEventKind::Inc { .. });
        brought.push(depth > 0);
        if let Some(name) = name.filter(|_| event.file.is_some_and(&mut *owned)) {
            said.insert(name);
            if here || depth > 0 {
                written.insert(name);
            }
        }
    }
    for (event, &brought) in stream.events.iter().zip(&brought) {
        let (id, names) = match event.kind {
            PpEventKind::Cond { cond, reads_lo, reads_hi, .. } => {
                let reads = stream.reads.get(reads_lo as usize..reads_hi as usize);
                (Id::Cond(cond), reads.unwrap_or_default().iter().map(|r| r.name).collect())
            }
            PpEventKind::Inc { row }
                if stream.incs.get(row as usize).is_some_and(|i| i.computed) =>
            {
                let defs = stream.inc_defs.get(&row).into_iter().flatten();
                let name = |&d: &u32| stream.defs.get(d as usize).map(|d| d.name);
                (Id::Row(row), defs.filter_map(name).collect::<Vec<u32>>())
            }
            _ => continue,
        };
        if read.contains_key(&id) {
            continue;
        }
        let ask = if !brought && names.iter().any(|name| written.contains(name))
            || changed
                && (event.file.is_some_and(&mut *owned)
                    || names.iter().any(|name| said.contains(name)))
        {
            Asked::IfReached
        } else if changed && !names.is_empty() {
            let text = |&name: &u32| stream.name_strs.get(name as usize).cloned();
            Asked::IfOwned(names.iter().filter_map(text).collect())
        } else {
            continue;
        };
        others.insert(id, ask);
    }
    others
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
        let asked = Asked::Always;
        out.push((id, Opener { file: path.clone(), offset, text: *text, nth, outcome, asked }));
    }
    Some(out)
}

/// The openers `ids` of the after image as `before` is asked for them.
/// One that has no place, or whose number is not known, is missing.
pub(crate) fn decided(
    inc: &Inclusions,
    sm: &SourceManager,
    paths: Paths<'_>,
    mut ids: HashMap<Id, Asked>,
) -> Vec<(Id, Opener)> {
    let mut places: BTreeMap<Vec<u8>, HashSet<u64>> = BTreeMap::new();
    for event in &inc.stream.events {
        let id = match event.kind {
            PpEventKind::Cond { cond, .. } => Id::Cond(cond),
            PpEventKind::Inc { row } => Id::Row(row),
            _ => continue,
        };
        if !ids.contains_key(&id) {
            continue;
        }
        let Some((file, offset)) = sm.offset_of(event.at) else { continue };
        let path = paths(file);
        if !path.is_empty() {
            places.entry(path).or_default().insert(u64::from(offset));
        }
    }
    let mut found = at_places(inc, sm, paths, &places).unwrap_or_default();
    found.retain_mut(|(id, opener)| {
        let asked = ids.remove(id);
        asked.map(|asked| opener.asked = asked).is_some()
    });
    found
}

/// For each of `asked`, openers of the after image with their offsets in the
/// before image, whether it did not turn: the before image (`inc`) reached the
/// same place as often before and had the same outcome there, or the opener is
/// asked for a reason that does not hold ([`Asked`]). `owned`: whether a file
/// of the before image is not read-only.
pub fn same_outcomes(
    inc: &Inclusions,
    sm: &SourceManager,
    paths: Paths<'_>,
    owned: &dyn Fn(&[u8]) -> bool,
    asked: &[Opener],
) -> Vec<bool> {
    let mut places: BTreeMap<Vec<u8>, HashSet<u64>> = BTreeMap::new();
    for opener in asked {
        places.entry(opener.file.clone()).or_default().insert(opener.offset);
    }
    let Some(found) = at_places(inc, sm, paths, &places) else { return vec![false; asked.len()] };
    let before: HashMap<_, _> =
        found.iter().map(|(_, o)| ((&o.file, o.offset, o.nth), &o.outcome)).collect();
    let stream = &inc.stream;
    let mut known: HashMap<FileId, bool> = HashMap::new();
    let mut said: HashSet<&str> = HashSet::new();
    for event in &stream.events {
        let name = match event.kind {
            PpEventKind::Define { def } => stream.defs.get(def as usize).map(|d| d.name),
            PpEventKind::Undef { name, .. } | PpEventKind::Stack { name } => Some(name),
            _ => None,
        };
        let (Some(name), Some(file)) = (name, event.file) else { continue };
        if *known.entry(file).or_insert_with(|| owned(&paths(file))) {
            said.extend(stream.name_strs.get(name as usize).map(|name| &**name));
        }
    }
    let same = |o: &Opener| {
        let outcome = before.get(&(&o.file, o.offset, o.nth));
        match &o.asked {
            Asked::Always => outcome == Some(&&o.outcome),
            Asked::IfReached => outcome.is_none_or(|&before| *before == o.outcome),
            Asked::IfOwned(names) => {
                outcome.is_none_or(|&before| *before == o.outcome)
                    || !names.iter().any(|name| said.contains(&**name))
            }
        }
    };
    asked.iter().map(same).collect()
}

#[cfg(test)]
mod tests {
    use slip_kiln::kiln::pp::CondKind;

    use super::*;

    #[test]
    fn an_edit_touches_the_bytes_it_wrote_or_removed_text_at() {
        let at = |pre_hi, post_lo, post_hi| Edits::At {
            spans: [OverlaySpan { pre_lo: 0, pre_hi, post_lo, post_hi }].into(),
            directives: DirectiveEdits::default(),
        };
        let written = at(0, 4, 7);
        let touched: Vec<u64> = (0..10).filter(|&i| written.touch(i, i + 1)).collect();
        assert_eq!(touched, [4, 5, 6]);
        assert!(written.touch(0, 10) && !written.touch(0, 4));
        // Text removed at the end of a range was its last.
        let removed = at(1, 4, 4);
        let touched: Vec<u64> = (0..10).filter(|&i| removed.touch(i, i + 1)).collect();
        assert_eq!(touched, [3, 4]);
        assert!(removed.touch(0, 4) && !removed.touch(0, 3) && !removed.touch(5, 9));
        assert!(at(1, 4, 7).touch(0, 4));
        assert!(!Edits::none().touch(0, 10) && Edits::Unknown.touch(0, 1));
        assert!(written.any() && Edits::Unknown.any() && !Edits::none().any());
        let directives = DirectiveEdits { changed: true, wrote: true };
        assert_eq!(Edits::Unknown.directives(), directives);
        assert_eq!(Edits::none().directives(), DirectiveEdits::default());
    }

    /// Whether the edit of `text` in `{-` removed `-}` and `{+` written `+}`
    /// changes the directives, and whether it writes one.
    fn edited(text: &str) -> (bool, bool) {
        let (mut pre, mut post, mut spans) = (String::new(), String::new(), Vec::new());
        let mut rest = text;
        while let Some(at) = rest.find("{-").into_iter().chain(rest.find("{+")).min() {
            let removed = rest[at..].starts_with("{-");
            let end = rest[at + 2..].find(if removed { "-}" } else { "+}" }).unwrap() + at + 2;
            pre.push_str(&rest[..at]);
            post.push_str(&rest[..at]);
            let (pre_lo, post_lo) = (pre.len() as u64, post.len() as u64);
            if removed { &mut pre } else { &mut post }.push_str(&rest[at + 2..end]);
            let (pre_hi, post_hi) = (pre.len() as u64, post.len() as u64);
            spans.push(OverlaySpan { pre_lo, pre_hi, post_lo, post_hi });
            rest = &rest[end + 2..];
        }
        pre.push_str(rest);
        post.push_str(rest);
        let out = directive_edits(pre.as_bytes(), post.as_bytes(), &spans);
        (out.changed, out.wrote)
    }

    #[test]
    fn an_edit_changes_the_directives_of_a_file_or_does_not() {
        for text in [
            "",
            "namespace {-old-}{+fresh+} {}\n#undef A\n",
            "#define A{- old::b-} {+fresh::b+}\n",
            "#define A(x{+, y+}) x\n",
            "#define A 7{- - 7-}\n",
            "{+namespace x {\n+}#undef A\n{+}\n+}",
            "// It{+ is+}.\n#undef A\n",
            "f({+\n+}\"#x\", {-/* #y */-} #z);\n",
        ] {
            assert_eq!(edited(text), (false, false), "{text}");
        }
        for text in ["{+#include \"a.h\"\n+}#undef A\n", "int a;\n{+#include <a.h>\n\n+}int b;\n"] {
            assert_eq!(edited(text), (false, true), "{text}");
        }
        for text in [
            "{-#undef A\n-}",
            "{+/*+}\n#undef A\n{+*/+}\n",
            "{+//+}#undef A\n",
            "// It{+ \\+}\n#undef A\n",
            "//{-\n-}#undef A\n",
            "#{-un-}{+ +}def A\n",
            "#define {-A-}{+B+} 1\n",
            "#define A{+B+} 1\n",
            "#include \"{-a-}{+b+}.h\"\n",
            "#if {-1-}{+0+}\n#endif\n",
            "{-?-}??=undef A\n",
            "auto s = R{-\"-}(\n#undef A\n)\";\n",
            "{-_Pragma(\"pop_macro(\\\"A\\\")\")\n-}",
            "#define P {-_Pragma(\"once\")-}\n",
        ] {
            assert_eq!(edited(text), (true, false), "{text}");
        }
        for text in [
            "{+#undef A\n+}",
            "{+%:undef A\n+}",
            "{+#define A\n+}",
            "{+#include A\n+}",
            "{+#if 0\n+}#undef A\n{+#endif\n+}",
        ] {
            assert_eq!(edited(text), (true, true), "{text}");
        }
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
            let ids = ids.map(|id| (id, Asked::Always)).collect();
            let mut found = decided(inc, sm, paths, ids);
            found.retain(|(_, opener)| opener.file == b"h.h");
            found.into_iter().map(|(_, opener)| opener).collect::<Vec<_>>()
        });
        let same = parsed(before, header, |inc, sm, paths| {
            same_outcomes(inc, sm, paths, &|_| true, &asked)
        });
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
