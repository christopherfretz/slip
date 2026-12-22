//! Namespace openings as Kiln's records tell them: the shared door of
//! `docs/design/09-namespace-migration.md` for WP-193 (block renames) and
//! the wraps of design 194r (`docs/design/notes/194r-plain-wrap.md`), from
//! the design revisit of 2026-11-30 (§3, §5; WP-193 package K1) and
//! design 194r's package K37 (WP-298).
//!
//! Every answer here is read from a Kiln record. Where no record answers,
//! the answer says so and the caller refuses: nothing here reads bytes or
//! tokens, re-derives macro state at a location, or runs lookup.
//!
//! - [`plain_opening`] and [`plain_chain`]: whether an opening (and every
//!   opening between a root and it) is *plain*, design 194r §2.2's premise
//!   P-open, from Kiln's `NamespaceDef` (`kiln/spec/ast.md` §19.4, Kiln
//!   WP-3850/WP-3875); a refusal names the first premise that fails
//!   ([`NotPlain`], the cause notes of §2.6). The only writer predicate of
//!   an opening.
//! - [`written_inline`]: whether one opening of a namespace is written
//!   `inline`, Kiln's per-opening record (`Ast::written_inline`).
//! - [`placement_admissible`]: whether a paste can go at a file offset,
//!   Kiln's `kiln_driver::placement_admissible` (Kiln WP-4046/WP-4063).
//! - [`macro_clear`]: whether any macro of the unit is named like an
//!   identifier, by membership in Kiln's record of definitions, with no
//!   liveness window (until Kiln records the macro state at a location, ask
//!   K-E: [`MACRO_STATE`]).

use kiln_ast::Ast;
use kiln_ast::decl::DeclKind;
use kiln_ast::decl_extents::NamespaceDef;
use kiln_ast::ids::DeclId;
use kiln_pp::{PpRecord, RecordFlags};
use kiln_source::{FileId, Loc, SourceManager};

pub use kiln_driver::{
    AssumedObservedArms, Placement, PlacementAssumptions, PlacementHazard, PlacementReason,
    SkippedDefinitionKind, WaivedArmTarget,
};

use crate::Unit;

/// The cause of a macro name the record cannot rule out: Kiln's macro state
/// at a location (ask K-E), or a record with no gap.
pub const MACRO_STATE: &str = "kiln/macro-state";

/// How one opening of a namespace is written ([`written_inline`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WrittenInline {
    /// Written without `inline`.
    Plain,
    /// Written `inline` (before `namespace`, or before its name in
    /// `namespace a::inline b`), spelled in the file or by a macro.
    Inline,
}

/// How the namespace opening `opening` is written: Kiln's per-opening
/// record (`Ast::written_inline`, `kiln/spec/ast.md` §19.4, Kiln WP-3850),
/// which is the `inline` token the parser consumed on this opening. An
/// extension of an inline namespace that omits `inline` is `Plain` (clang
/// warns, `-Winline-namespace-reopened-noninline`), although the entity is
/// inline ([namespace.def.general]/3); `inline` from a macro is `Inline`,
/// and an `inline` that a macro defines away is not one.
///
/// `None` when Kiln has no record of the opening: `opening` is not a
/// namespace opening the parser built, or the unit was parsed without the
/// declaration-extent table (`ParseOptions::written`). The caller refuses.
pub fn written_inline(ast: &Ast, opening: DeclId) -> Option<WrittenInline> {
    ast.namespace_def(opening)?;
    Some(if ast.written_inline(opening).is_some() {
        WrittenInline::Inline
    } else {
        WrittenInline::Plain
    })
}

/// Why an opening is not plain ([`plain_opening`]): the first premise of
/// design 194r §2.2 (P-open) that fails, in that order. [`NotPlain::note`]
/// is its cause note (§2.6, `not_plain:<name>`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NotPlain {
    /// Kiln has no `NamespaceDef` for the declaration: not a namespace
    /// opening the parser built, or the declaration-extent table is off.
    NoRecord,
    /// `inline` is written on the opening, or the namespace is inline (an
    /// extension of an inline namespace that omits the keyword).
    Inline,
    /// The header holds an attribute-specifier, kept, ignored or dropped.
    Attrs,
    /// A header token is not spelled where it stands: it comes from a
    /// macro, or a `_Pragma`, an empty macro or a directive lies between
    /// two header tokens.
    NotSpelled,
    /// The namespace has no name.
    Anonymous,
    /// The `namespace` keyword or a brace is a macro location.
    MacroBrace,
    /// The keyword and the braces are not all in one inclusion instance of
    /// one file, or the body has no `}` (error recovery at end of file).
    Split,
    /// The lexical parent is neither a namespace nor the translation unit
    /// (`extern "C++" {`, `export`); for [`plain_chain`], also an opening
    /// that is not lexically under the root.
    Parent,
}

impl NotPlain {
    /// The premise's name, snake case (`inline`, `not_spelled`, ...).
    pub const fn name(self) -> &'static str {
        match self {
            NotPlain::NoRecord => "no_record",
            NotPlain::Inline => "inline",
            NotPlain::Attrs => "attrs",
            NotPlain::NotSpelled => "not_spelled",
            NotPlain::Anonymous => "anonymous",
            NotPlain::MacroBrace => "macro_brace",
            NotPlain::Split => "split",
            NotPlain::Parent => "parent",
        }
    }

    /// The cause note of a refusal for it (design 194r §2.6):
    /// `not_plain:<name>`.
    pub fn note(self) -> String {
        format!("not_plain:{}", self.name())
    }
}

impl std::fmt::Display for NotPlain {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// A plain opening ([`plain_opening`]): Kiln's record and where its
/// keyword and braces are, as byte offsets of the one inclusion instance
/// of `file` that holds them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlainOpening {
    /// Kiln's record of the opening.
    pub def: NamespaceDef,
    /// The file of the keyword and the braces.
    pub file: FileId,
    /// The offset of the `namespace` keyword.
    pub namespace_kw: u32,
    /// The offset of the `{`.
    pub lbrace: u32,
    /// The offset of the `}`.
    pub rbrace: u32,
}

/// Whether the namespace opening `decl` is *plain* (design 194r §2.2,
/// premise P-open), read from Kiln's `NamespaceDef` only
/// (`Ast::namespace_def`, `kiln/spec/ast.md` §19.4): it has a record, no
/// `inline` (written, or the entity's), no attribute, nothing not spelled
/// in the header, a name, a keyword and both braces at file locations in
/// one inclusion instance of one file, and a namespace or the translation
/// unit as lexical parent.
///
/// A nested-name opening (`namespace a::b::c {`) is one header and one
/// brace pair: `decl` is plain only when every component of its definition
/// is (`DeclExtents::namespace_openings`), its own record first, then the
/// others in source order. A comment, a line splice or a digraph in the
/// header does not matter: nothing copies a header.
///
/// # Errors
/// The first premise that fails ([`NotPlain`]).
pub fn plain_opening(unit: &Unit<'_>, decl: DeclId) -> Result<PlainOpening, NotPlain> {
    read_plain_opening(unit, decl, false)
}

fn read_plain_opening(
    unit: &Unit<'_>,
    decl: DeclId,
    allow_anonymous: bool,
) -> Result<PlainOpening, NotPlain> {
    let ast = unit.ast();
    let sm = unit.sm();
    let own = plain_record(ast, sm, decl, allow_anonymous)?;
    for other in ast.decl_extents.namespace_openings(decl) {
        if other != decl {
            plain_record(ast, sm, other, allow_anonymous)?;
        }
    }
    Ok(own)
}

/// [`plain_opening`] for one record, without the other components.
fn plain_record(
    ast: &Ast,
    sm: &SourceManager,
    decl: DeclId,
    allow_anonymous: bool,
) -> Result<PlainOpening, NotPlain> {
    let def = ast.namespace_def(decl).ok_or(NotPlain::NoRecord)?;
    let entity = ast.decls.namespace(decl).ok_or(NotPlain::NoRecord)?;
    if def.inline_kw.is_some() || entity.is_inline() {
        return Err(NotPlain::Inline);
    }
    if def.has_attrs {
        return Err(NotPlain::Attrs);
    }
    if def.not_spelled {
        return Err(NotPlain::NotSpelled);
    }
    if def.name.is_none() && !allow_anonymous {
        return Err(NotPlain::Anonymous);
    }
    if def.namespace_kw.is_macro() || def.lbrace.is_macro() || def.rbrace.is_some_and(Loc::is_macro)
    {
        return Err(NotPlain::MacroBrace);
    }
    let rbrace = def.rbrace.ok_or(NotPlain::Split)?;
    if sm.same_entry_distance(def.namespace_kw, def.lbrace).is_none()
        || sm.same_entry_distance(def.namespace_kw, rbrace).is_none()
    {
        return Err(NotPlain::Split);
    }
    let (Some((file, namespace_kw)), Some((lfile, lbrace)), Some((rfile, rbrace))) =
        (sm.offset_of(def.namespace_kw), sm.offset_of(def.lbrace), sm.offset_of(rbrace))
    else {
        return Err(NotPlain::Split);
    };
    if lfile != file || rfile != file {
        return Err(NotPlain::Split);
    }
    if !matches!(ast.decls.get(def.parent).kind(), DeclKind::Namespace | DeclKind::TranslationUnit)
    {
        return Err(NotPlain::Parent);
    }
    Ok(PlainOpening { def, file, namespace_kw, lbrace, rbrace })
}

/// Why a chain is not plain ([`plain_chain`]): the opening, and the first
/// premise it fails.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotPlainAt {
    /// The opening that is not plain.
    pub decl: DeclId,
    /// Why ([`plain_opening`]).
    pub why: NotPlain,
}

/// Whether the chain from the root opening `root` to the opening
/// `innermost` is plain (design 194r §2.2, "a plain chain"): `innermost`,
/// each opening lexically between it and `root` (each `NamespaceDef`'s
/// `parent`, the enclosing opening itself, not the namespace's first
/// declaration), and `root`, each by [`plain_opening`] (so every component
/// of a nested-name opening on the way too). The plain openings, root
/// first.
///
/// # Errors
/// A descendant may be anonymous. The caller certifies its split with Kiln.
///
/// The innermost opening that is not plain and why, checked from
/// `innermost` outward; [`NotPlain::Parent`] at the outermost opening
/// reached when `root` is not lexically around `innermost`.
pub fn plain_chain(
    unit: &Unit<'_>,
    root: DeclId,
    innermost: DeclId,
) -> Result<Vec<PlainOpening>, NotPlainAt> {
    let ast = unit.ast();
    let mut chain = Vec::new();
    let mut at = innermost;
    loop {
        let p =
            read_plain_opening(unit, at, at != root).map_err(|why| NotPlainAt { decl: at, why })?;
        chain.push(p);
        if at == root {
            break;
        }
        if ast.decls.get(p.def.parent).kind() != DeclKind::Namespace {
            return Err(NotPlainAt { decl: at, why: NotPlain::Parent });
        }
        at = p.def.parent;
    }
    chain.reverse();
    Ok(chain)
}

/// A root-to-member chain for a checked rule M cut. Each declaration provides
/// the names and raw brace identity of its header, including macro deliveries.
pub fn reopen_chain(
    unit: &Unit<'_>,
    root: DeclId,
    inner: DeclId,
) -> Result<Vec<NamespaceDef>, NotPlainAt> {
    let ast = unit.ast();
    let mut chain = Vec::new();
    let mut at = inner;
    loop {
        let refusal = |why| NotPlainAt { decl: at, why };
        let def = ast.namespace_def(at).ok_or_else(|| refusal(NotPlain::NoRecord))?;
        let entity = ast.decls.namespace(at).ok_or_else(|| refusal(NotPlain::NoRecord))?;
        if def.inline_kw.is_some() || entity.is_inline() {
            return Err(refusal(NotPlain::Inline));
        }
        if def.has_attrs {
            return Err(refusal(NotPlain::Attrs));
        }
        if def.name.is_none() {
            return Err(refusal(NotPlain::Anonymous));
        }
        chain.push(def);
        if at == root {
            break;
        }
        if ast.decls.get(def.parent).kind() != DeclKind::Namespace {
            return Err(refusal(NotPlain::Parent));
        }
        at = def.parent;
    }
    chain.reverse();
    Ok(chain)
}

/// Whether text can be pasted at decoded byte `offset` of `file` (Kiln's
/// `kiln_driver::placement_admissible`, WP-4046/WP-4063, `kiln/spec/ast.md`
/// §4.3.1); [`Unit::placement_admissible`] for a unit.
///
/// # Errors
/// Kiln's first violated condition; [`PlacementReason::NoRecord`] when `pp`
/// is `None`.
pub fn placement_admissible(
    ast: &Ast,
    sm: &SourceManager,
    pp: Option<&PpRecord>,
    file: FileId,
    offset: u32,
) -> Result<Placement, PlacementReason> {
    let Some(pp) = pp else { return Err(PlacementReason::NoRecord) };
    kiln_driver::placement_admissible(ast, sm, pp, file, offset)
}

/// The opening and neighbours of a proposed cut under Kiln's A5 discovery
/// options. A caller may use these to construct a candidate for the judge.
/// This intentionally returns no certificate or placement assumptions.
#[must_use]
pub fn proposed_cut(unit: &Unit<'_>, file: FileId, offset: u32) -> Option<Placement> {
    let evidence = kiln_driver::placement_admissible_with_options(
        unit.ast(),
        unit.sm(),
        unit.pp_record()?,
        file,
        offset,
        &PlacementOptions::with_a5_discover_all(),
    )
    .ok()?;
    evidence
        .assumptions
        .contains(PlacementAssumptions::A5_EXTERNAL_DEFS_NEUTRAL)
        .then_some(evidence.placement)
}

pub use kiln_driver::{
    A5ExternalMacroPolicy, AssumedExternalMacros, ExternalMacroNeutrality, PlacementOptions,
};

/// Why a unit's placement query refused a position: Kiln's own reason, or a
/// Slip-side policy that refused a position Kiln admitted. A Kiln reason
/// means Kiln answered it; Slip never reports its own refusal as one.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PlacementRefusal {
    /// Kiln refused the position.
    Kiln(PlacementReason),
    /// Kiln admitted the position on A6 observed arms (or A5 macros' arms)
    /// that the database has not closed for its key: the arms are unknown,
    /// the key was not seen in discovery, or another command reads an arm
    /// this one waived.
    ArmsUnclosed,
}

impl From<PlacementReason> for PlacementRefusal {
    fn from(reason: PlacementReason) -> Self {
        Self::Kiln(reason)
    }
}

/// Kiln's reason prints as Kiln prints it.
impl std::fmt::Debug for PlacementRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Kiln(reason) => reason.fmt(f),
            Self::ArmsUnclosed => f.write_str("ArmsUnclosed"),
        }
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
    fn namespaces(ast: &crate::kiln::ast::Ast) -> Vec<(String, Option<WrittenInline>)> {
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
    fn readings(tag: &str, src: &str) -> (Vec<(String, Option<WrittenInline>)>, usize) {
        let (r, errors, _) = readings_msg(tag, src);
        (r, errors)
    }

    /// [`readings`], with the outcome's message.
    fn readings_msg(tag: &str, src: &str) -> (Vec<(String, Option<WrittenInline>)>, usize, String) {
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

    /// Kiln's per-opening record (WP-298, K37): `inline` written on the
    /// opening, spelled or from a macro, is `Inline`; an extension of an
    /// inline namespace that omits it is `Plain`; an `inline` defined away
    /// by an empty macro is not one.
    #[test]
    fn written_inline_reads_kilns_per_opening_record() {
        type Case<'a> = (&'a str, &'a str, &'a [(&'a str, WrittenInline)]);
        use WrittenInline::{Inline, Plain};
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
                &[("q", Inline), ("q", Inline), ("q", Plain)],
            ),
            (
                "later-inline-macro",
                "#define INL inline\ninline namespace q {}\nINL namespace q {}\n",
                &[("q", Inline), ("q", Inline)],
            ),
            (
                "empty-inline-macro",
                "namespace a { inline namespace v {} }\n#define inline\nnamespace a::inline v {}\n",
                &[("a", Plain), ("v", Inline), ("a", Plain), ("v", Plain)],
            ),
            (
                "nested",
                "namespace a::inline b::c {}\n",
                &[("a", Plain), ("b", Inline), ("c", Plain)],
            ),
        ];
        for (tag, src, want) in cases {
            let (got, errors) = readings(&format!("k37-reading-{tag}"), src);
            assert_eq!(errors, 0, "{tag}");
            let want: Vec<(String, Option<WrittenInline>)> =
                want.iter().map(|(n, r)| ((*n).to_owned(), Some(*r))).collect();
            assert_eq!(got, want, "{tag}");
        }
    }

    /// Re-check j's WA-J1 shape, the lib reading `zz_review193j_define_in_args`
    /// made permanent: a `#define` inside a macro's arguments makes the second
    /// opening `namespace a::inline a::legacy`, with `legacy` written plain
    /// (clang warns "inline namespace reopened as a non-inline namespace").
    /// The fix-round-9 reader read it `Inline`; WP-193 K1 read every later
    /// opening of the inline `a::a` and `a::a::legacy` `Unknown`; Kiln's
    /// record (WP-298) reads the inner `a` written `inline` (by the macro)
    /// and `legacy` plain. The same in a header.
    #[test]
    fn wa_j1_define_in_macro_arguments_reads_kilns_record() {
        use WrittenInline::{Inline, Plain};
        let first = "namespace a { inline namespace a { inline namespace legacy {} } }\n";
        let opening =
            "#define F(...) __VA_ARGS__\nF(X a::\n#define X namespace a::inline\nlegacy {})\n";
        let want: Vec<(String, Option<WrittenInline>)> = [
            ("a", Plain),
            ("a", Inline),
            ("legacy", Inline),
            ("a", Plain),
            ("a", Inline),
            ("legacy", Plain),
        ]
        .iter()
        .map(|(n, r)| ((*n).to_owned(), Some(*r)))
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

    /// No record, no answer: a unit parsed without the declaration-extent
    /// table, and a declaration that is not a namespace opening.
    #[test]
    fn written_inline_without_a_record_is_none() {
        let exe = std::env::current_exe().unwrap();
        let files: &[(&str, &[u8])] = &[("main.cpp", b"inline namespace q { int x; }\n")];
        let tree = Tree::new(exe.parent().unwrap(), "k37-no-record", files).unwrap();
        let obs = tree.observer("main.cpp", "c++20", &[]);
        for written in [false, true] {
            let o = ParseOptions { written, pp_record: true, ..ParseOptions::default() };
            let (_, r) = tree
                .parse(&obs, &o, |unit| {
                    let ast = unit.ast();
                    ast.decls
                        .ids()
                        .filter(|&d| !ast.decls.get(d).has(DeclFlags::IMPLICIT))
                        .map(|d| (ast.decls.get(d).kind(), written_inline(ast, d)))
                        .collect::<Vec<_>>()
                })
                .unwrap();
            let got = r.unwrap();
            let ns: Vec<_> = got.iter().filter(|(k, _)| *k == DeclKind::Namespace).collect();
            assert_eq!(ns.len(), 1, "{written}");
            let want = written.then_some(WrittenInline::Inline);
            assert_eq!(ns[0].1, want, "{written}");
            assert!(
                got.iter().filter(|(k, _)| *k != DeclKind::Namespace).all(|(_, w)| w.is_none()),
                "{written}: {got:?}"
            );
        }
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
