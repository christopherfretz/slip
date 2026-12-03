//! Namespace openings as Kiln's records tell them: the shared door of
//! `docs/design/09-namespace-migration.md` for WP-193 (block renames) and
//! WP-194 (wraps), from the design revisit of 2026-11-30 (§3, §5; WP-193
//! package K1).
//!
//! Every answer here is read from a Kiln record. Where no record answers,
//! the answer is `Unknown` with the name of the Kiln query that would (a
//! `kiln/<query>` cause), and the caller refuses: nothing here reads bytes
//! or tokens, re-derives macro state at a location, or runs lookup.
//!
//! - [`written_inline`]: whether one opening of a namespace is written
//!   `inline`, from the entity's inline flag and its first declaration
//!   (until Kiln WP-3850 records the bit per opening: [`WRITTEN_INLINE`]).
//! - [`macro_clear`]: whether any macro of the unit is named like an
//!   identifier, by membership in Kiln's record of definitions, with no
//!   liveness window (until Kiln records the macro state at a location, ask
//!   K-E: [`MACRO_STATE`]).

use kiln_ast::Ast;
use kiln_ast::ids::DeclId;
use kiln_pp::{PpRecord, RecordFlags};
use kiln_source::{FileId, Loc, SourceManager};

pub use kiln_driver::{Placement, PlacementReason};

/// Whether namespace closing/reopening text can be pasted at decoded byte
/// `offset` of `file` (`kiln_driver::placement_admissible`, Kiln WP-4046 /
/// WP-4063).
///
/// Returns `Err(PlacementReason::NoRecord)` when `pp` is `None`.
pub fn placement_admissible(
    ast: &Ast,
    sm: &SourceManager,
    pp: Option<&PpRecord>,
    file: FileId,
    offset: u32,
) -> Result<Placement, PlacementReason> {
    let Some(pp) = pp else {
        return Err(PlacementReason::NoRecord);
    };
    kiln_driver::placement_admissible(ast, sm, pp, file, offset)
}

/// The cause of an opening whose written `inline` Kiln does not record:
/// Kiln WP-3850's per-opening bit.
pub const WRITTEN_INLINE: &str = "kiln/written-inline";

/// Alias kept for WP-194 callers naming the written-`inline` query constant.
pub const WRITTEN_INLINE_QUERY: &str = WRITTEN_INLINE;

/// The cause of a macro name the record cannot rule out: Kiln's macro state
/// at a location (ask K-E), or a record with no gap.
pub const MACRO_STATE: &str = "kiln/macro-state";

/// How one opening of a namespace is written ([`written_inline`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WrittenInline {
    /// Written without `inline`.
    Plain,
    /// Written `inline` (before `namespace`, or before its name in
    /// `namespace a::inline b`).
    Inline,
    /// No Kiln record tells; the `kiln/<query>` that would. The caller
    /// refuses.
    Unknown(&'static str),
}

/// How the namespace opening `opening` is written, from Kiln's records only:
///
/// - **The entity is not inline: `Plain`, by theorem.** Kiln rejects `inline`
///   on an extension of a non-inline namespace
///   (`sema_inline_namespace_mismatch`, `kiln_sema` `decl.rs`
///   `check_namespace_inline_mismatch`, [namespace.def.general]/3), so a
///   unit whose openings Slip reads has none, and the first declaration of a
///   non-inline namespace is not written `inline` by definition.
/// - **The entity is inline and `opening` is its first declaration
///   (`Ast::first`): `Inline`.** An entity is inline only if its first
///   declaration says so.
/// - **Anything else: `Unknown(`[`WRITTEN_INLINE`]`)`.** A later opening of an
///   inline namespace may omit `inline` (clang warns,
///   `-Winline-namespace-reopened-noninline`) and Kiln gives every
///   declaration the original's flag. Kiln WP-3850 will record the bit per
///   opening. So does a declaration that is not a namespace.
///
/// The entity's flag is the first declaration's
/// (`NamespaceData::is_inline` of `Ast::first`).
pub fn written_inline(ast: &Ast, opening: DeclId) -> WrittenInline {
    if ast.decls.namespace(opening).is_none() {
        return WrittenInline::Unknown(WRITTEN_INLINE);
    }
    let first = ast.first(opening);
    let Some(entity) = ast.decls.namespace(first) else {
        return WrittenInline::Unknown(WRITTEN_INLINE);
    };
    if !entity.is_inline() {
        WrittenInline::Plain
    } else if first == opening {
        WrittenInline::Inline
    } else {
        WrittenInline::Unknown(WRITTEN_INLINE)
    }
}

/// Whether a macro of the unit is named like an identifier
/// ([`macro_clear`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MacroClear {
    /// No definition of the record is named so.
    Clear,
    /// The `#` of each definition named so, in the record's order (an
    /// invalid `Loc` for a command-line, predefined or builtin one). Not
    /// empty.
    Defined(Vec<Loc>),
    /// The record cannot rule a definition out ([`MACRO_STATE`]).
    Unknown(&'static str),
}

/// Whether any macro definition of the unit is named `name`, by membership in
/// Kiln's record of definitions ([`PpRecord::defs`]: `#define`s in any file,
/// `-D`, predefined and builtin ones, a definition later undefined or
/// replaced included). There is no liveness window: a definition anywhere in
/// the unit counts, before or after any location, so no macro state at a
/// location is re-derived here.
///
/// `Unknown(`[`MACRO_STATE`]`)` when the record cannot list every
/// definition: there is no record, its scope is not `Full` (a `Structure`
/// record lists none), or it has a gap in what it saw made: `RESTORED` (a PCH
/// or a preprocessor-state record) or `IMPORTED` (a module built from its
/// declaration image, or a header unit's macros not seen made).
pub fn macro_clear(pp: Option<&PpRecord>, symbols: &kiln_lex::Interner, name: &[u8]) -> MacroClear {
    let Some(pp) = pp else { return MacroClear::Unknown(MACRO_STATE) };
    if record_gap(pp) {
        return MacroClear::Unknown(MACRO_STATE);
    }
    let hits: Vec<Loc> = pp
        .defs()
        .iter()
        .filter(|d| d.def.name().as_str(symbols).as_bytes() == name)
        .map(|d| d.hash)
        .collect();
    if hits.is_empty() { MacroClear::Clear } else { MacroClear::Defined(hits) }
}

/// Whether the record may miss a definition ([`macro_clear`]).
fn record_gap(pp: &PpRecord) -> bool {
    !pp.scope().is_full()
        || pp.gaps().contains(RecordFlags::RESTORED)
        || pp.gaps().contains(RecordFlags::IMPORTED)
}

#[cfg(test)]
mod tests {
    use super::{MacroClear, WrittenInline, macro_clear, written_inline};
    use crate::ParseOptions;
    use crate::kiln::ast::decl::{DeclFlags, DeclKind};
    use crate::kiln::ast::types::TypeNames;
    use crate::tree::Tree;

    /// Each written namespace declaration of `ast` (not Kiln's implicit `std`)
    /// with its reading, in declaration order.
    fn namespaces(ast: &crate::kiln::ast::Ast) -> Vec<(String, WrittenInline)> {
        ast.decls
            .ids()
            .filter(|&d| {
                let n = ast.decls.get(d);
                n.kind() == DeclKind::Namespace && !n.has(DeclFlags::IMPLICIT)
            })
            .map(|d| {
                let mut name = String::new();
                ast.write_decl_name(d, false, &mut name);
                (name, written_inline(ast, d))
            })
            .collect()
    }

    /// Each namespace declaration of `src` with its reading, in declaration
    /// order, and the number of errors of the unit.
    fn readings(tag: &str, src: &str) -> (Vec<(String, WrittenInline)>, usize) {
        let (r, errors, _) = readings_msg(tag, src);
        (r, errors)
    }

    /// [`readings`], with the outcome's message.
    fn readings_msg(tag: &str, src: &str) -> (Vec<(String, WrittenInline)>, usize, String) {
        let exe = std::env::current_exe().unwrap();
        let files: &[(&str, &[u8])] = &[("main.cpp", src.as_bytes())];
        let tree = Tree::new(exe.parent().unwrap(), tag, files).unwrap();
        let obs = tree.observer("main.cpp", "c++20", &[]);
        let o = ParseOptions { written: true, pp_record: true, ..ParseOptions::default() };
        let (shard, r) = tree.parse(&obs, &o, |unit| namespaces(unit.ast())).unwrap();
        (r.unwrap_or_default(), shard.outcome.errors as usize, shard.outcome.message)
    }

    /// The theorem's premise: Kiln rejects `inline` on an extension of a
    /// non-inline namespace, in each form, written plainly or through a macro.
    #[test]
    fn an_inline_extension_of_a_non_inline_namespace_is_a_kiln_error() {
        let cases = [
            ("plain", "namespace p {}\ninline namespace p {}\n"),
            ("nested", "namespace a { namespace p {} }\nnamespace a::inline p {}\n"),
            ("macro-keyword", "#define INL inline\nnamespace p {}\nINL namespace p {}\n"),
            ("macro-header", "#define OPEN(n) inline namespace n\nnamespace p {}\nOPEN(p) {}\n"),
            (
                "macro-nested",
                "#define INL inline\nnamespace a { namespace p {} }\nnamespace a::INL p {}\n",
            ),
        ];
        for (tag, src) in cases {
            let (_, errors, message) = readings_msg(&format!("k1-mismatch-{tag}"), src);
            assert!(
                errors > 0,
                "{tag}: Kiln accepted an inline extension of a non-inline namespace"
            );
            assert!(
                message.contains("non-inline namespace cannot be reopened as inline"),
                "{tag}: {message}"
            );
        }
    }

    /// A non-inline namespace: every opening `Plain`, the first included,
    /// written plainly or through a macro; an inline one: its first opening
    /// `Inline`, any later one `Unknown`.
    #[test]
    fn written_inline_reads_the_entity_flag_and_the_first_declaration() {
        type Case<'a> = (&'a str, &'a str, &'a [(&'a str, WrittenInline)]);
        use WrittenInline::{Inline, Plain, Unknown};
        let unk = Unknown(super::WRITTEN_INLINE);
        let cases: &[Case<'_>] = &[
            ("first-plain", "namespace p {}\nnamespace p {}\n", &[("p", Plain), ("p", Plain)]),
            (
                "first-plain-macro",
                "#define OPEN(n) namespace n\n#define N p\nOPEN(p) {}\nnamespace N {}\n",
                &[("p", Plain), ("p", Plain)],
            ),
            ("first-plain-macro-keyword", "#define INL\nINL namespace p {}\n", &[("p", Plain)]),
            ("first-inline", "inline namespace q {}\n", &[("q", Inline)]),
            ("first-inline-macro", "#define INL inline\nINL namespace q {}\n", &[("q", Inline)]),
            (
                "later-inline",
                "inline namespace q {}\ninline namespace q {}\nnamespace q {}\n",
                &[("q", Inline), ("q", unk), ("q", unk)],
            ),
            (
                "nested",
                "namespace a::inline b::c {}\n",
                &[("a", Plain), ("b", Inline), ("c", Plain)],
            ),
        ];
        for (tag, src, want) in cases {
            let (got, errors) = readings(&format!("k1-reading-{tag}"), src);
            assert_eq!(errors, 0, "{tag}");
            let want: Vec<(String, WrittenInline)> =
                want.iter().map(|(n, r)| ((*n).to_owned(), *r)).collect();
            assert_eq!(got, want, "{tag}");
        }
    }

    /// Re-check j's WA-J1 shape, the lib reading `zz_review193j_define_in_args`
    /// made permanent: a `#define` inside a macro's arguments makes the second
    /// opening `namespace a::inline a::legacy`, with `legacy` written plain
    /// (clang warns "inline namespace reopened as a non-inline namespace").
    /// The fix-round-9 reader read it `Inline`; here every later opening of the
    /// inline `a::a` and `a::a::legacy` is `Unknown`, and only the first
    /// declarations answer. The same in a header.
    #[test]
    fn wa_j1_define_in_macro_arguments_reads_unknown() {
        use WrittenInline::{Inline, Plain, Unknown};
        let unk = Unknown(super::WRITTEN_INLINE);
        let first = "namespace a { inline namespace a { inline namespace legacy {} } }\n";
        let opening =
            "#define F(...) __VA_ARGS__\nF(X a::\n#define X namespace a::inline\nlegacy {})\n";
        let want: Vec<(String, WrittenInline)> = [
            ("a", Plain),
            ("a", Inline),
            ("legacy", Inline),
            ("a", Plain),
            ("a", unk),
            ("legacy", unk),
        ]
        .iter()
        .map(|(n, r)| ((*n).to_owned(), *r))
        .collect();
        let (got, errors) = readings("k1-wa-j1", &format!("{first}{opening}"));
        assert_eq!(errors, 0);
        assert_eq!(got, want);
        let exe = std::env::current_exe().unwrap();
        let main = format!("{first}#include \"m.h\"\n");
        let files: &[(&str, &[u8])] = &[("m.h", opening.as_bytes()), ("main.cpp", main.as_bytes())];
        let tree = Tree::new(exe.parent().unwrap(), "k1-wa-j1-header", files).unwrap();
        let obs = tree.observer("main.cpp", "c++20", &[]);
        let o = ParseOptions { written: true, pp_record: true, ..ParseOptions::default() };
        let (shard, r) = tree.parse(&obs, &o, |unit| namespaces(unit.ast())).unwrap();
        assert_eq!(shard.outcome.errors, 0);
        assert_eq!(r.unwrap(), want);
    }

    /// Membership in the record, with no liveness: a macro defined after,
    /// or undefined before, still counts; a command-line one too.
    #[test]
    fn macro_clear_is_membership_in_the_record() {
        let exe = std::env::current_exe().unwrap();
        let src = "#define acme 1\n#undef acme\nnamespace p {}\n#define late x\n";
        let files: &[(&str, &[u8])] = &[("main.cpp", src.as_bytes())];
        let tree = Tree::new(exe.parent().unwrap(), "k1-macro-clear", files).unwrap();
        let obs = tree.observer("main.cpp", "c++20", &["-Dcmd=2"]);
        let o = ParseOptions { written: true, pp_record: true, ..ParseOptions::default() };
        let (_, r) = tree
            .parse(&obs, &o, |unit| {
                let sym = unit.ast().symbols();
                let pp = unit.pp_record();
                let n = |s: &str| match macro_clear(pp, sym, s.as_bytes()) {
                    MacroClear::Clear => 0,
                    MacroClear::Defined(v) => v.len(),
                    MacroClear::Unknown(_) => usize::MAX,
                };
                (n("acme"), n("late"), n("cmd"), n("p"), macro_clear(None, sym, b"p"))
            })
            .unwrap();
        let (acme, late, cmd, p, none) = r.unwrap();
        assert_eq!((acme, late, cmd, p), (1, 1, 1, 0));
        assert_eq!(none, MacroClear::Unknown(super::MACRO_STATE));
    }
}
