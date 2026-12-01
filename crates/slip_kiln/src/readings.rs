//! The readings of each file of a unit, as Kiln's preprocessing record tells
//! them: the door of the reading guard (WA-K1, `docs/wp/WP-193.md` package
//! K2, design note of 2026-11-30 §2).
//!
//! A **reading** of a file is one instance of it in the unit: the main file,
//! or one `Entered`, `Imported` or `Embedded` row of the record naming it.
//! For each instance this module answers which byte ranges it skips (the
//! groups of not-taken and not-evaluated conditional directives) and which
//! instance a location belongs to. Everything is `Loc` arithmetic on
//! Kiln's rows: nothing here reads a byte of a file, lexes, or decides where
//! a token starts.
//!
//! - The group of a skipped directive is Kiln's own extent,
//!   [`PpRecord::group`]: from the end of the directive's line to the `#` of
//!   the next directive of its conditional (to the end of the inclusion when
//!   unterminated). Chaining conditionals is the interim; the removal is
//!   Kiln WP-3840's skipped extents ([`SKIPPED_EXTENTS`], ledger row 48 of
//!   `docs/requests/kiln-workarounds.md`).
//! - An instance is **opaque** when the record does not say how it was read:
//!   an import, an `#embed`, or any record with a gap (no record at all, a
//!   scope that is not full, `RESTORED`, `IMPORTED`, a truncated record).
//!   Every byte of it counts as lexed and nothing as recorded, so the caller
//!   refuses ([`PER_INCLUSION_READING`]).
//! - An `Embedded` row names no file (its resource is a path string, and
//!   comparing paths is not ours to do): such a reading is
//!   [`Readings::unattributed`], and the caller treats every file it cares
//!   about as having an opaque reading (ledger row 47), until Kiln gives the
//!   row its `FileId`.

use std::collections::{BTreeMap, HashMap};

use kiln_pp::{CondIx, CondKind, CondOutcome, IncContext, IncOutcome, PpRecord};
use kiln_source::{FileId, Loc, SourceManager};

use crate::Unit;

/// The cause of a reading the record does not describe (an import, an
/// `#embed`, a record with a gap): a per-inclusion reading from Kiln.
pub const PER_INCLUSION_READING: &str = "kiln/per-inclusion-reading";

/// The Kiln record that would replace chaining conditionals for skipped
/// ranges: WP-3840's skipped extents.
pub const SKIPPED_EXTENTS: &str = "kiln/skipped-extents";

/// What kind of row an instance is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstanceKind {
    /// The main file.
    Main,
    /// An `Entered` row (`#include`, `#include_next`, `#import`, `-include`).
    Entered,
    /// An `Imported` row (a header unit).
    Imported,
    /// An `Embedded` row (`#embed`).
    Embedded,
}

/// One reading of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instance {
    /// Byte 0 of the instance's range (the main file's, or `Entered`'s
    /// `base`); invalid for a row with no range of its own.
    pub base: Loc,
    /// The row.
    pub kind: InstanceKind,
    /// The record does not say how this instance was read: every byte is
    /// lexed and nothing is recorded. Then `skipped` is empty.
    pub opaque: bool,
    /// The skipped groups, `[lo, hi)` file byte offsets, ascending and
    /// disjoint, each non-empty.
    pub skipped: Vec<(u64, u64)>,
}

/// Whether a reading lexes a byte range ([`Readings::lexes`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lexes {
    /// The range lies inside one skipped group.
    None,
    /// The reading lexes some byte of it.
    Some,
    /// The reading is opaque.
    Opaque,
}

/// Every reading of every file of a unit ([`Readings::of`]).
#[allow(missing_debug_implementations, reason = "borrows the unit's source manager and record")]
pub struct Readings<'u> {
    sm: &'u SourceManager,
    pp: Option<&'u PpRecord>,
    files: BTreeMap<FileId, Vec<Instance>>,
    main: Option<(FileId, usize)>,
    by_inc: HashMap<usize, (FileId, usize)>,
    unattributed: Vec<InstanceKind>,
    complete: bool,
}

impl<'u> Readings<'u> {
    /// The readings of `unit`. Fails closed: with no record, or a record
    /// with a gap, every instance is opaque ([`Readings::is_complete`] is
    /// `false`), and a file the unit read with no row at all has none here.
    pub fn of(unit: &Unit<'u>) -> Readings<'u> {
        Readings::from_parts(unit.sm(), unit.pp_record(), unit.main_file())
    }

    fn from_parts(
        sm: &'u SourceManager,
        pp: Option<&'u PpRecord>,
        main_file: Option<FileId>,
    ) -> Readings<'u> {
        let mut r = Readings {
            sm,
            pp,
            files: BTreeMap::new(),
            main: None,
            by_inc: HashMap::new(),
            unattributed: Vec::new(),
            complete: pp.is_some_and(|pp| pp.is_complete() && pp.scope().is_full()),
        };
        let complete = r.complete;
        if let Some(main) = main_file {
            let v = r.files.entry(main).or_default();
            r.main = Some((main, v.len()));
            v.push(Instance {
                base: sm.loc(main, 0),
                kind: InstanceKind::Main,
                opaque: !complete,
                skipped: Vec::new(),
            });
        }
        let Some(pp) = pp else { return r };
        for (i, inc) in pp.incs().iter().enumerate() {
            let (kind, base) = match inc.outcome {
                IncOutcome::Entered { base } => (InstanceKind::Entered, base),
                IncOutcome::Imported => (InstanceKind::Imported, Loc::INVALID),
                IncOutcome::Embedded => (InstanceKind::Embedded, Loc::INVALID),
                _ => continue,
            };
            let Some(file) = inc.file else {
                r.unattributed.push(kind);
                continue;
            };
            let opaque = !complete || kind != InstanceKind::Entered;
            let v = r.files.entry(file).or_default();
            r.by_inc.insert(i, (file, v.len()));
            v.push(Instance { base, kind, opaque, skipped: Vec::new() });
        }
        r.add_skipped(pp);
        r
    }

    /// Attributes each skipped group to its instance (by the context of its
    /// directive's `#`); a group the record cannot place makes the unit
    /// incomplete, and overlapping groups make their instance opaque.
    fn add_skipped(&mut self, pp: &PpRecord) {
        let sm = self.sm;
        for (c, x) in pp.conds().iter().enumerate() {
            if !matches!(x.outcome(), CondOutcome::NotTaken | CondOutcome::NotEvaluated)
                || x.kind() == CondKind::Endif
            {
                continue;
            }
            let Some(span) = pp.group(sm, CondIx::from_index(c)) else { continue };
            let at = match pp.inclusion_of(sm, x.hash) {
                IncContext::Main => self.main,
                IncContext::Inclusion(ix) => self.by_inc.get(&ix.index()).copied(),
                // The predefines buffer is no file of anyone's.
                IncContext::Builtin => continue,
                IncContext::Imported { .. } | IncContext::Unknown => None,
            };
            let lo = sm.offset_of(span.lo);
            let Some(((file, idx), (lf, lo))) = at.zip(lo) else {
                self.fail_closed();
                return;
            };
            let (lo, hi) =
                (u64::from(lo), u64::from(lo) + u64::from(span.hi.to_raw() - span.lo.to_raw()));
            if lf != file || span.hi.to_raw() < span.lo.to_raw() {
                self.fail_closed();
                return;
            }
            if lo < hi {
                self.files.get_mut(&file).expect("instance file")[idx].skipped.push((lo, hi));
            }
        }
        for inst in self.files.values_mut().flatten() {
            inst.skipped.sort_unstable();
            if inst.opaque || inst.skipped.windows(2).any(|w| w[1].0 < w[0].1) {
                inst.opaque = true;
                inst.skipped.clear();
            }
        }
    }

    fn fail_closed(&mut self) {
        self.complete = false;
        for inst in self.files.values_mut().flatten() {
            inst.opaque = true;
            inst.skipped.clear();
        }
    }

    /// The record is complete and every skipped group was placed: an
    /// `Entered` and the main instance are not opaque.
    pub fn is_complete(&self) -> bool {
        self.complete
    }

    /// The files with an instance, ascending.
    pub fn files(&self) -> impl Iterator<Item = FileId> + '_ {
        self.files.keys().copied()
    }

    /// The instances of `file`, in entry order (empty: the unit has no row
    /// that reads it).
    pub fn instances(&self, file: FileId) -> &[Instance] {
        self.files.get(&file).map_or(&[], Vec::as_slice)
    }

    /// The readings whose row names no file (an `Embedded` row, whose
    /// resource is a path string only): the caller counts an opaque reading
    /// of every file it cares about (ledger row 47).
    pub fn unattributed(&self) -> &[InstanceKind] {
        &self.unattributed
    }

    /// The files the record names only in a query row ([`PpRecord::queries`]
    /// with `file` set) and in no instance: probed for existence, no byte
    /// lexed. Kiln sets `file` for `__has_include` and not for `__has_embed`,
    /// so a file only `__has_embed` probes is not here (WP-193 re-check l
    /// finding 3; a Kiln request): its caller reads it as unrecorded, which
    /// over-refuses. Ascending. Empty when
    /// there is no record. The caller decides what a probe accounts for
    /// (with an unattributed row, a probed file may still have been embedded).
    pub fn probed(&self) -> Vec<FileId> {
        let Some(pp) = self.pp else { return Vec::new() };
        let mut v: Vec<FileId> =
            pp.queries().filter_map(|q| q.file).filter(|f| self.instances(*f).is_empty()).collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    /// The instance holding `loc`, as `(file, index in instances(file),
    /// offset)`. A macro location is placed by its expansion location (the
    /// file position of the outermost invocation), as Kiln's
    /// [`PpRecord::inclusion_of`] does. `None` when no instance holds it.
    pub fn instance_of(&self, loc: Loc) -> Option<(FileId, usize, u64)> {
        let pp = self.pp?;
        let (file, idx) = match pp.inclusion_of(self.sm, loc) {
            IncContext::Main => self.main?,
            IncContext::Inclusion(ix) => *self.by_inc.get(&ix.index())?,
            _ => return None,
        };
        let (_, off) = self.sm.offset_of(self.sm.expansion_loc(loc))?;
        Some((file, idx, u64::from(off)))
    }

    /// Whether instance `i` of `file` lexes any byte of `[lo, hi)`.
    pub fn lexes(&self, file: FileId, i: usize, lo: u64, hi: u64) -> Lexes {
        let Some(inst) = self.instances(file).get(i) else { return Lexes::Opaque };
        if inst.opaque {
            return Lexes::Opaque;
        }
        let at = inst.skipped.partition_point(|&(_, h)| h <= lo);
        if inst.skipped.get(at).is_some_and(|&(l, h)| l <= lo && hi <= h) {
            Lexes::None
        } else {
            Lexes::Some
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{InstanceKind, Lexes, Readings};
    use crate::ParseOptions;
    use crate::kiln::ast::decl::DeclKind;
    use crate::kiln::ast::types::TypeNames;
    use crate::tree::Tree;

    /// `(path, instances as (kind, opaque, skipped))` for each file of the
    /// unit of `files` (main `main.cpp`), its namespace openings as
    /// `(path, instance index, offset of full.lo, the same for full.hi)`, and
    /// the unattributed readings.
    type Inst = (InstanceKind, bool, Vec<(u64, u64)>);
    type Open = (String, Option<(String, usize, u64)>, Option<(String, usize, u64)>);
    type Out = (Vec<(String, Vec<Inst>)>, Vec<Open>, Vec<InstanceKind>, bool);

    fn read(tag: &str, files: &[(&str, &str)], args: &[&str]) -> Out {
        let exe = std::env::current_exe().unwrap();
        let bytes: Vec<(&str, &[u8])> = files.iter().map(|(p, t)| (*p, t.as_bytes())).collect();
        let tree = Tree::new(exe.parent().unwrap(), tag, &bytes).unwrap();
        let obs = tree.observer("main.cpp", "c++20", args);
        let o = ParseOptions { written: true, pp_record: true, ..ParseOptions::default() };
        let (_, r) = tree
            .parse(&obs, &o, |unit| {
                let rd = Readings::of(unit);
                let sm = unit.sm();
                let name = |f| {
                    let p = sm.file_name(f);
                    p.rsplit('/').next().unwrap_or(p).to_owned()
                };
                let files = rd
                    .files()
                    .map(|f| {
                        let v = rd
                            .instances(f)
                            .iter()
                            .map(|i| (i.kind, i.opaque, i.skipped.clone()))
                            .collect();
                        (name(f), v)
                    })
                    .collect();
                let ast = unit.ast();
                let mut opens = Vec::new();
                for d in ast.decls.ids() {
                    if ast.decls.get(d).kind() != DeclKind::Namespace {
                        continue;
                    }
                    let Some(ext) = ast.decl_extents.get(d) else { continue };
                    let mut n = String::new();
                    ast.write_decl_name(d, false, &mut n);
                    let at = |l| rd.instance_of(l).map(|(f, i, o)| (name(f), i, o));
                    opens.push((n, at(ext.full.lo), at(ext.full.hi)));
                }
                (files, opens, rd.unattributed().to_vec(), rd.is_complete())
            })
            .unwrap();
        r.unwrap()
    }

    fn skipped_of(tag: &str, src: &str) -> Vec<(u64, u64)> {
        let (files, _, _, complete) = read(tag, &[("main.cpp", src)], &[]);
        assert!(complete, "{tag}");
        assert_eq!(files.len(), 1, "{tag}");
        let insts = &files[0].1;
        assert_eq!(insts.len(), 1, "{tag}");
        assert_eq!(insts[0].0, InstanceKind::Main);
        assert!(!insts[0].1, "{tag}: opaque");
        insts[0].2.clone()
    }

    /// `[lo, hi)` of the first `a` to the `#` of the line starting with `b`
    /// (from the newline ending `a`'s line).
    fn range(src: &str, after_line: &str, to_line: &str) -> (u64, u64) {
        let lo = src.find(after_line).unwrap() + after_line.len();
        let hi = src[lo..].find(to_line).unwrap() + lo;
        (lo as u64, hi as u64)
    }

    /// The skipped group of each shape: from the newline of the directive's
    /// line to the `#` of the next directive of its conditional.
    #[test]
    fn the_skipped_group_of_if_elif_else_and_nested_dead_groups() {
        // `#if 0`: its group.
        let s = "#if 0\nint a;\n#endif\nint b;\n";
        assert_eq!(skipped_of("rd-if", s), vec![range(s, "#if 0", "#endif")]);
        // `#if 1` / `#elif 1` (not evaluated) / `#else` (not taken).
        let s = "#if 1\nint a;\n#elif 1\nint b;\n#else\nint c;\n#endif\n";
        assert_eq!(
            skipped_of("rd-elif", s),
            vec![range(s, "#elif 1", "#else"), range(s, "#else", "#endif")]
        );
        // `#if 0` / `#elif 1` (taken) / `#else`.
        let s = "#if 0\nint a;\n#elif 1\nint b;\n#else\nint c;\n#endif\n";
        assert_eq!(
            skipped_of("rd-elif-taken", s),
            vec![range(s, "#if 0", "#elif"), range(s, "#else", "#endif")]
        );
        // `#else` taken.
        let s = "#ifdef NOPE\nint a;\n#else\nint b;\n#endif\n";
        assert_eq!(skipped_of("rd-else", s), vec![range(s, "#ifdef NOPE", "#else")]);
        // Nested dead groups: one range, the outer group, nothing inside it.
        let s = "#if 0\n#if 1\nint a;\n#else\nint b;\n#endif\n#endif\nint c;\n";
        let outer_end = s.rfind("#endif").unwrap() as u64;
        assert_eq!(skipped_of("rd-nested", s), vec![(5, outer_end)]);
        // Nested taken / skipped inside a taken group.
        let s = "#if 1\n#if 0\nint a;\n#endif\n#endif\n";
        assert_eq!(skipped_of("rd-nested-live", s), vec![range(s, "#if 0", "#endif")]);
    }

    /// An unterminated group runs to the end of the file (an erroneous unit:
    /// refusing it is fine).
    #[test]
    fn an_unterminated_group_runs_to_end_of_file() {
        let s = "int a;\n#if 0\nint b;\n";
        let (files, _, _, _) = read("rd-unterminated", &[("main.cpp", s)], &[]);
        let insts = &files[0].1;
        assert_eq!(insts[0].2, vec![(12, s.len() as u64)]);
        // In a header: to the end of that inclusion.
        let h = "#if 0\nint b;\n";
        let (files, _, _, _) = read(
            "rd-unterminated-h",
            &[("h.h", h), ("main.cpp", "#include \"h.h\"\nint a;\n")],
            &[],
        );
        let hh = files.iter().find(|(n, _)| n == "h.h").unwrap();
        assert_eq!(hh.1[0].2, vec![(5, h.len() as u64)]);
    }

    /// Each inclusion of a header is its own instance with its own skipped
    /// groups, and an opening is placed in the instance that lexed it,
    /// including one a macro writes (by its invocation).
    #[test]
    fn instances_and_the_attribution_of_a_macro_written_opening() {
        let h = "#ifdef ONE\nnamespace one {}\n#else\nOPEN(two) }\n#endif\n";
        let main = "#define OPEN(n) namespace n {\n#define ONE\n#include \"h.h\"\n#undef ONE\n#include \"h.h\"\n";
        let (files, opens, unattr, complete) =
            read("rd-instances", &[("h.h", h), ("main.cpp", main)], &[]);
        assert!(complete && unattr.is_empty());
        let hh = &files.iter().find(|(n, _)| n == "h.h").unwrap().1;
        assert_eq!(hh.len(), 2);
        assert_eq!(hh[0], (InstanceKind::Entered, false, vec![range(h, "#else", "#endif")]));
        assert_eq!(hh[1], (InstanceKind::Entered, false, vec![range(h, "#ifdef ONE", "#else")]));
        let open = |n: &str| opens.iter().find(|o| o.0 == n).unwrap().clone();
        let one = open("one");
        assert_eq!(one.1, Some(("h.h".to_owned(), 0, 11)));
        assert_eq!(one.2.as_ref().map(|x| (x.0.as_str(), x.1)), Some(("h.h", 0)));
        let two = open("two");
        let at = h.find("OPEN").unwrap() as u64;
        assert_eq!(two.1, Some(("h.h".to_owned(), 1, at)));
        assert_eq!(two.2.as_ref().map(|x| (x.0.as_str(), x.1)), Some(("h.h", 1)));
    }

    /// A namespace opened by one header and closed by another: its two ends
    /// are in different instances, and both are placed.
    #[test]
    fn the_ends_of_a_begin_end_pair_are_in_two_instances() {
        let b = "namespace legacy {\n";
        let e = "}\n";
        let main = "#include \"begin.h\"\nint x;\n#include \"end.h\"\n";
        let (_, opens, _, _) =
            read("rd-begin-end", &[("begin.h", b), ("end.h", e), ("main.cpp", main)], &[]);
        let o = opens.iter().find(|o| o.0 == "legacy").unwrap();
        assert_eq!(o.1, Some(("begin.h".to_owned(), 0, 0)));
        assert_eq!(o.2.as_ref().map(|x| (x.0.as_str(), x.1)), Some(("end.h", 0)));
    }

    /// `lexes`: a range inside one skipped group is not lexed; one that
    /// crosses a group's edge is.
    #[test]
    fn lexes_is_inside_one_skipped_group() {
        let s = "#if 0\nint a;\n#endif\nint b;\n";
        let exe = std::env::current_exe().unwrap();
        let tree =
            Tree::new(exe.parent().unwrap(), "rd-lexes", &[("main.cpp", s.as_bytes())]).unwrap();
        let obs = tree.observer("main.cpp", "c++20", &[]);
        let o = ParseOptions { written: true, pp_record: true, ..ParseOptions::default() };
        let (_, r) = tree
            .parse(&obs, &o, |unit| {
                let rd = Readings::of(unit);
                let f = unit.main_file().unwrap();
                (
                    rd.lexes(f, 0, 6, 12),
                    rd.lexes(f, 0, 5, 13),
                    rd.lexes(f, 0, 19, 25),
                    rd.lexes(f, 0, 0, 4),
                )
            })
            .unwrap();
        assert_eq!(r.unwrap(), (Lexes::None, Lexes::None, Lexes::Some, Lexes::Some));
    }

    /// The record's gaps (`RecordFlags`): a unit whose record is not complete
    /// has every reading opaque. IMPORTED: a named module's unit built from
    /// its image. RESTORED: a PCH snapshot installed (`-include-pch`).
    fn gap_readings(
        tag: &str,
        files: &[(&str, &str)],
        build: &[&str],
        args: &[&str],
    ) -> Result<(bool, Vec<bool>), String> {
        let exe = std::env::current_exe().unwrap();
        let bytes: Vec<(&str, &[u8])> = files.iter().map(|(p, t)| (*p, t.as_bytes())).collect();
        let tree = Tree::new(exe.parent().unwrap(), tag, &bytes).unwrap();
        let root = tree.root().to_string_lossy().into_owned();
        let sub = |w: &&str| w.replace('@', &format!("{root}/"));
        let build: Vec<String> = build.iter().map(sub).collect();
        let build: Vec<&str> = build.iter().map(String::as_str).collect();
        crate::tree::run_kiln(&build).map_err(|n| format!("kiln++ exit {n}"))?;
        let args: Vec<String> = args.iter().map(sub).collect();
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let obs = tree.observer("main.cpp", "c++20", &args);
        let o = ParseOptions { written: true, pp_record: true, ..ParseOptions::default() };
        let (_, r) = tree.parse(&obs, &o, |unit| {
            let rd = Readings::of(unit);
            let opaque =
                rd.files().flat_map(|f| rd.instances(f).iter().map(|i| i.opaque)).collect();
            (rd.is_complete(), opaque)
        })?;
        let r = r.ok_or("no unit")?;
        let _ = std::fs::remove_file(format!("{root}/m.pcm"));
        let _ = std::fs::remove_file(format!("{root}/p.h.pch"));
        Ok(r)
    }

    /// IMPORTED (194 re-check f, item 3): a unit importing a named module has
    /// an incomplete record, and its main file's reading is opaque. RESTORED:
    /// a PCH observer is refused before any unit is made (`slip_cli` `g1`
    /// `implicit_pch_is_not_g1_but_rejected`), so no restored record reaches
    /// the door; the day one does, `is_complete` is false for it the same way
    /// and this test must assert its readings opaque instead.
    #[test]
    fn a_record_with_a_gap_makes_every_reading_opaque() {
        let main = "import m;\nnamespace legacy { int f() { return v; } }\n";
        let m = "export module m;\nexport int v = 42;\n";
        let r = gap_readings(
            "rd-gap-imported",
            &[("m.cppm", m), ("main.cpp", main)],
            &[
                "-std=c++20",
                "-fkiln-bmi-image",
                "-fkiln-reproducible-time",
                "--precompile",
                "@m.cppm",
                "-o",
                "@m.pcm",
            ],
            &["-fkiln-bmi-image", "-fmodule-file=m=@m.pcm"],
        );
        assert_eq!(r, Ok((false, vec![true])), "imported");
        let main = "#include \"p.h\"\nnamespace legacy { int f() { return P; } }\n";
        let r = gap_readings(
            "rd-gap-restored",
            &[("p.h", "#define P 1\n"), ("main.cpp", main)],
            &["-std=c++20", "-x", "c++-header", "@p.h", "-o", "@p.h.pch"],
            &["-include-pch", "@p.h.pch"],
        );
        assert!(r.is_err(), "restored: a PCH observer made a unit: {r:?}");
    }
}
