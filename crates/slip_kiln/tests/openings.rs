//! `slip_kiln::openings` over Kiln's namespace-definition records (WP-298,
//! design 194r K37, `docs/design/notes/194r-plain-wrap.md` §2.2 and §6):
//! [`plain_opening`] and [`plain_chain`] (premise P-open), [`written_inline`]
//! (Kiln's per-opening `inline`) and [`placement_admissible`] (Kiln's paste
//! certificate), one test per shape of the design's probes
//! (`docs/design/notes/194r-probes/zz_fable194r.rs.txt`, `probe1.out`).
//!
//! Every unit is a [`Tree`] under the work root (`common::work_root()`),
//! parsed by the production parse with the declaration-extent table and
//! the preprocessing record on. Each opening is rendered with its name,
//! its `plain_opening` answer and its `written_inline` answer, in
//! declaration order.

mod common;

use slip_kiln::ParseOptions;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::types::TypeNames;
use slip_kiln::openings::{
    NotPlain, NotPlainAt, Placement, PlacementReason, WrittenInline, plain_chain, plain_opening,
    written_inline,
};
use slip_kiln::tree::Tree;
use slip_model::Phase;

// ---------------------------------------------------------------------
// Harness.

/// Parses `files` with `main` as the main file and calls `f` on the unit;
/// panics unless the unit has no error (or `errors_ok`).
fn with_unit<R: Send>(
    tag: &str,
    files: &[(&str, &[u8])],
    main: &str,
    errors_ok: bool,
    f: impl FnOnce(&Unit<'_>) -> R + Send,
) -> R {
    let parent = case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let tree = Tree::new(&parent, &format!("k37-{tag}"), files).unwrap();
    let obs = tree.observer(main, "c++20", &[]);
    let mut opts = ParseOptions::default();
    opts.pp_record = true;
    opts.written = true;
    let (shard, r) = slip_kiln::parse_observer_with(&obs, Phase::Map, 0, opts, f).unwrap();
    if !errors_ok {
        assert_eq!(shard.outcome.errors, 0, "{tag}: {}", shard.outcome.message);
    }
    r.unwrap()
}

/// The name of declaration `d` as Kiln writes it.
fn name(unit: &Unit<'_>, d: DeclId) -> String {
    let mut s = String::new();
    unit.ast().write_decl_name(d, false, &mut s);
    s
}

/// `plain` or `not_plain:<why>`.
fn plain_text(unit: &Unit<'_>, d: DeclId) -> String {
    match plain_opening(unit, d) {
        Ok(_) => "plain".to_owned(),
        Err(why) => why.note(),
    }
}

/// `inline`, `plain` or `none` ([`written_inline`]).
fn inline_text(unit: &Unit<'_>, d: DeclId) -> &'static str {
    match written_inline(unit.ast(), d) {
        Some(WrittenInline::Inline) => "inline",
        Some(WrittenInline::Plain) => "plain",
        None => "none",
    }
}

/// Each opening of the unit (Kiln's `namespace_defs`, declaration order):
/// `name: <plain_opening> written=<written_inline>`.
fn openings(unit: &Unit<'_>) -> Vec<String> {
    let ast = unit.ast();
    ast.namespace_defs()
        .filter(|def| !ast.decls.get(def.decl).has(DeclFlags::IMPLICIT))
        .map(|def| {
            format!(
                "{}: {} written={}",
                name(unit, def.decl),
                plain_text(unit, def.decl),
                inline_text(unit, def.decl)
            )
        })
        .collect()
}

/// The openings of a one-file unit `a.cpp`.
fn openings_of(tag: &str, src: &str) -> Vec<String> {
    with_unit(tag, &[("a.cpp", src.as_bytes())], "a.cpp", false, openings)
}

fn check(tag: &str, src: &str, want: &[&str]) {
    assert_eq!(openings_of(tag, src), want, "{tag}");
}

/// The openings of the unit in declaration order, not implicit.
fn opening_ids(unit: &Unit<'_>) -> Vec<DeclId> {
    let ast = unit.ast();
    ast.namespace_defs()
        .filter(|def| !ast.decls.get(def.decl).has(DeclFlags::IMPLICIT))
        .map(|def| def.decl)
        .collect()
}

// ---------------------------------------------------------------------
// P-open, one test per probe shape (design 194r §6).

/// `inline-ext`: an extension of an inline namespace that omits `inline`
/// is not plain (the entity is inline: mutant M4), and Kiln records it
/// written plain.
#[test]
fn plain_inline_ext() {
    check(
        "inline-ext",
        "inline namespace v { int a; }\nnamespace v { int b; }\ninline namespace v { int c; }\n",
        &[
            "v: not_plain:inline written=inline",
            "v: not_plain:inline written=plain",
            "v: not_plain:inline written=inline",
        ],
    );
}

/// `f1-define-fi`: `#define FI inline` on the line before an opening does
/// not write `inline` on it; the opening extends an inline namespace, so
/// it is not plain all the same. The roots stay plain.
#[test]
fn inline_kw_f1_define_fi() {
    check(
        "f1-define-fi",
        "namespace legacy { inline namespace v1 { int s; } }\nnamespace legacy {\n#define FI inline\nnamespace v1 { int m; } }\n",
        &[
            "legacy: plain written=plain",
            "v1: not_plain:inline written=inline",
            "legacy: plain written=plain",
            "v1: not_plain:inline written=plain",
        ],
    );
}

/// `f7-inl-macro`: `inline` from a macro is written `inline`; the root
/// component of `legacy::INL v1` is not spelled (its first failed premise:
/// the component's own record first).
#[test]
fn inline_kw_f7_inl_macro() {
    check(
        "f7-inl-macro",
        "#define INL inline\nnamespace legacy::INL v1 { int s; }\nINL namespace w { int t; }\n",
        &[
            "legacy: not_plain:not_spelled written=plain",
            "v1: not_plain:inline written=inline",
            "w: not_plain:inline written=inline",
        ],
    );
}

/// `ha1-empty-inline`: `#define inline` (empty) makes `legacy::inline v1`
/// write no `inline`, and the header not spelled.
#[test]
fn inline_kw_ha1_empty_inline() {
    check(
        "ha1-empty-inline",
        "namespace legacy { inline namespace v1 { int s; } }\n#define inline\nnamespace legacy::inline v1 { int m; }\n",
        &[
            "legacy: plain written=plain",
            "v1: not_plain:inline written=inline",
            "legacy: not_plain:not_spelled written=plain",
            "v1: not_plain:inline written=plain",
        ],
    );
}

/// `inline` on an extension of a non-inline namespace: Kiln rejects the
/// unit and still records the keyword; the entity is not inline, so only
/// `inline_kw` says so (mutant M3).
#[test]
fn inline_kw_on_a_non_inline_extension() {
    let got = with_unit(
        "inline-kw-only",
        &[("a.cpp", b"namespace p { int a; }\ninline namespace p { int b; }\n")],
        "a.cpp",
        true,
        openings,
    );
    assert_eq!(got, ["p: plain written=plain", "p: not_plain:inline written=inline"]);
}

/// `d15-dropped-attr`: an attribute sema drops still counts (mutant M1).
#[test]
fn plain_d15_dropped_attr() {
    check(
        "d15-dropped-attr",
        "namespace [[gnu::frob(X)]] legacy { int m;\n#define X )\nint s; }\n",
        &["legacy: not_plain:attrs written=plain"],
    );
}

/// `q4d-vis-macro`: an attribute from a macro is an attribute first.
#[test]
fn plain_q4d_vis_macro() {
    check(
        "q4d-vis-macro",
        "#define VIS __attribute__((visibility(\"hidden\")))\nnamespace VIS legacy { int m; int s; }\n",
        &["legacy: not_plain:attrs written=plain"],
    );
}

/// `gnu-attr`: GNU and standard attributes.
#[test]
fn plain_gnu_attr() {
    check(
        "gnu-attr",
        "namespace __attribute__((visibility(\"hidden\"))) legacy { int m; int s; }\nnamespace [[deprecated]] dd { int q; }\n",
        &["legacy: not_plain:attrs written=plain", "dd: not_plain:attrs written=plain"],
    );
}

/// `comment`: comments and newlines in the header do not matter.
#[test]
fn plain_comment() {
    check(
        "comment",
        "namespace legacy /* c */ { int m; }\nnamespace\nlegacy2\n// x\n{ int s; }\n",
        &["legacy: plain written=plain", "legacy2: plain written=plain"],
    );
}

/// `digraph`: `<%` and `%>` are braces.
#[test]
fn plain_digraph() {
    check("digraph", "namespace legacy <% int m; int s; %>\n", &["legacy: plain written=plain"]);
}

/// `macro-open`: a header from a macro is not spelled; a `}` from a macro
/// is a macro brace.
#[test]
fn plain_macro_open() {
    check(
        "macro-open",
        "#define BEGIN namespace legacy {\n#define END }\nBEGIN int m; END\nnamespace legacy2 { int q; END\n",
        &[
            "legacy: not_plain:not_spelled written=plain",
            "legacy2: not_plain:macro_brace written=plain",
        ],
    );
}

/// `pragma-in-head`: a `_Pragma`, from a macro or written, between header
/// tokens.
#[test]
fn plain_pragma_in_head() {
    check(
        "pragma-in-head",
        "#define PUSHX _Pragma(\"push_macro(\\\"X\\\")\")\nnamespace legacy PUSHX { int m; }\nnamespace l2 _Pragma(\"once\") { int k; }\n",
        &["legacy: not_plain:not_spelled written=plain", "l2: not_plain:not_spelled written=plain"],
    );
}

/// `name-macro`: a name from a macro, and an empty macro in the header.
#[test]
fn plain_name_macro() {
    check(
        "name-macro",
        "#define NM v1\n#define EMPTY\nnamespace legacy::NM { int m; }\nnamespace EMPTY l3 { int z; }\n",
        &[
            "legacy: not_plain:not_spelled written=plain",
            "v1: not_plain:not_spelled written=plain",
            "l3: not_plain:not_spelled written=plain",
        ],
    );
}

/// `directive-in-head`: a directive between the name and the `{`
/// (mutant M2).
#[test]
fn plain_directive_in_head() {
    check(
        "directive-in-head",
        "namespace legacy\n#pragma push_macro(\"X\")\n{ int m; }\n",
        &["legacy: not_plain:not_spelled written=plain"],
    );
}

/// `nested`: each component of `a::b::c` is plain; an anonymous namespace
/// is not; nor is an opening in a linkage block (mutant M5).
#[test]
fn plain_nested() {
    check(
        "nested",
        "namespace a::b::c { int m; }\nnamespace { int anon; }\nextern \"C++\" { namespace lk { int q; } }\n",
        &[
            "a: plain written=plain",
            "b: plain written=plain",
            "c: plain written=plain",
            ": not_plain:anonymous written=plain",
            "lk: not_plain:parent written=plain",
        ],
    );
}

/// `splice-ucn`: a line splice in the name and a UCN name are plain.
#[test]
fn plain_splice_ucn() {
    check(
        "splice-ucn",
        "namespace leg\\\nacy { int m; }\nnamespace l\\u00e9 { int q; }\n",
        &["legacy: plain written=plain", "l\u{e9}: plain written=plain"],
    );
}

/// An `export namespace` and an opening in `export { }`: the parent is an
/// export, not plain.
#[test]
fn plain_export_parent() {
    let got = with_unit(
        "export",
        &[("a.cppm", b"export module m;\nexport namespace e1 { int a; }\nexport { namespace e2 { int b; } }\nnamespace e3 { int c; }\n")],
        "a.cppm",
        false,
        openings,
    );
    assert_eq!(
        got,
        [
            "e1: not_plain:parent written=plain",
            "e2: not_plain:parent written=plain",
            "e3: plain written=plain"
        ]
    );
}

/// The `}` in another file than the `namespace` keyword and the `{`.
#[test]
fn plain_split_across_files() {
    let got = with_unit(
        "split",
        &[
            ("close.h", b"int m;\n}\n"),
            ("a.cpp", b"namespace legacy {\n#include \"close.h\"\nnamespace ok { }\n"),
        ],
        "a.cpp",
        false,
        openings,
    );
    assert_eq!(got, ["legacy: not_plain:split written=plain", "ok: plain written=plain"]);
}

/// The `namespace` keyword and `{` in one inclusion of `x.h`, the `}` in the
/// next inclusion of the same file (review 298 SF-1): one file, two
/// instances, so the braces are not one entry's (`same_entry_distance`).
#[test]
fn plain_braces_in_two_instances_of_one_file() {
    let x = "#ifndef FIRST\n#define FIRST\nnamespace m16 {\nint a;\n#else\nint b;\n}\n#endif\n";
    let got = with_unit(
        "two-instances",
        &[("x.h", x.as_bytes()), ("a.cpp", b"#include \"x.h\"\n#include \"x.h\"\n")],
        "a.cpp",
        false,
        openings,
    );
    assert_eq!(got, ["m16: not_plain:split written=plain"]);
}

/// The same opening in a header read twice: each reading is plain (the
/// placement certificate, not P-open, refuses the second reading).
#[test]
fn plain_header_read_twice() {
    let got = with_unit(
        "twice",
        &[
            ("u.h", b"namespace legacy {\nint m1();\n}\n"),
            ("a.cpp", b"#include \"u.h\"\n#include \"u.h\"\n"),
        ],
        "a.cpp",
        false,
        openings,
    );
    assert_eq!(got, ["legacy: plain written=plain", "legacy: plain written=plain"]);
}

/// A plain opening's keyword and braces are where the record says, in its
/// file (a digraph brace included).
#[test]
fn plain_opening_offsets() {
    let src = "namespace legacy /* c */ { int m; }\nnamespace l2 <% int s; %>\n";
    let got = with_unit("offsets", &[("a.cpp", src.as_bytes())], "a.cpp", false, |unit| {
        opening_ids(unit)
            .into_iter()
            .map(|d| {
                let p = plain_opening(unit, d).unwrap();
                assert_eq!(p.def.decl, d);
                let text = unit.sm().text(p.file);
                let at = |o: u32, n: usize| text[o as usize..o as usize + n].to_owned();
                (at(p.namespace_kw, 9), at(p.lbrace, 1), p.lbrace, p.rbrace)
            })
            .collect::<Vec<_>>()
    });
    assert_eq!(
        got,
        [
            ("namespace".to_owned(), "{".to_owned(), 25, 34),
            ("namespace".to_owned(), "<".to_owned(), 49, 59)
        ]
    );
    assert_eq!(&src[34..35], "}");
    assert_eq!(&src[59..61], "%>");
}

/// A nested-name opening is plain only when every component is: each
/// component of `a::inline b::c` answers `inline` (the component's own
/// record first, then the others in source order).
#[test]
fn plain_nested_name_every_component() {
    check(
        "nested-inline",
        "namespace a::inline b::c { int m; }\n",
        &[
            "a: not_plain:inline written=plain",
            "b: not_plain:inline written=inline",
            "c: not_plain:inline written=plain",
        ],
    );
    check(
        "nested-inline-last",
        "namespace a::b::inline c { int m; }\n",
        &[
            "a: not_plain:inline written=plain",
            "b: not_plain:inline written=plain",
            "c: not_plain:inline written=inline",
        ],
    );
}

// ---------------------------------------------------------------------
// The chain (design 194r §2.2, "a plain chain"; mutant M6).

/// [`plain_chain`] from the first opening named `root` to the last opening
/// named `innermost`: the chain's names, or the failing opening's name
/// and why.
fn chain(
    tag: &str,
    src: &str,
    root: &str,
    innermost: &str,
) -> Result<Vec<String>, (String, NotPlain)> {
    with_unit(tag, &[("a.cpp", src.as_bytes())], "a.cpp", false, |unit| {
        let ids = opening_ids(unit);
        let r = *ids.iter().find(|&&d| name(unit, d) == root).unwrap();
        let i = *ids.iter().rev().find(|&&d| name(unit, d) == innermost).unwrap();
        plain_chain(unit, r, i)
            .map(|c| c.iter().map(|p| name(unit, p.def.decl)).collect())
            .map_err(|NotPlainAt { decl, why }| (name(unit, decl), why))
    })
}

#[test]
fn plain_chain_all_plain() {
    let src = "namespace legacy { namespace a::b { namespace w { int m; } } }\n";
    assert_eq!(
        chain("chain-ok", src, "legacy", "w"),
        Ok(vec!["legacy".into(), "a".into(), "b".into(), "w".into()])
    );
    assert_eq!(chain("chain-self", src, "w", "w"), Ok(vec!["w".into()]));
}

/// An inline opening between the root and the innermost opening.
#[test]
fn plain_chain_non_plain_middle() {
    let src = "namespace legacy { inline namespace v { namespace w { int m; } } }\n";
    assert_eq!(chain("chain-mid", src, "legacy", "w"), Err(("v".into(), NotPlain::Inline)));
}

/// A non-plain root, and a nested-name root whose outer component (outside
/// the chain, sharing its brace) is not plain.
#[test]
fn plain_chain_non_plain_root() {
    let src = "namespace [[deprecated]] legacy { namespace w { int m; } }\n";
    assert_eq!(chain("chain-root", src, "legacy", "w"), Err(("legacy".into(), NotPlain::Attrs)));
    let src = "namespace a::inline v::legacy { namespace w { int m; } }\n";
    assert_eq!(chain("chain-group", src, "legacy", "w"), Err(("legacy".into(), NotPlain::Inline)));
}

/// The chain follows each opening's lexical parent, the enclosing opening
/// itself: the reopening `namespace O {` (not spelled) encloses `w`, not
/// the namespace's plain first opening.
#[test]
fn plain_chain_parent_is_the_enclosing_opening() {
    let src =
        "namespace legacy { int s; }\n#define O legacy\nnamespace O { namespace w { int m; } }\n";
    let got = with_unit("chain-reopen", &[("a.cpp", src.as_bytes())], "a.cpp", false, |unit| {
        let ids = opening_ids(unit);
        let (first, second, w) = (ids[0], ids[1], ids[2]);
        assert_eq!(unit.ast().namespace_def(w).unwrap().parent, second);
        (
            plain_chain(unit, second, w).map(|c| c.len()),
            plain_chain(unit, first, w).map(|c| c.len()),
        )
    });
    let second_fails = |r: &Result<usize, NotPlainAt>| {
        matches!(r, Err(NotPlainAt { why: NotPlain::NotSpelled, .. }))
    };
    assert!(second_fails(&got.0), "{got:?}");
    assert!(second_fails(&got.1), "{got:?}");
}

/// An innermost opening not lexically under the root.
#[test]
fn plain_chain_root_not_around() {
    let src = "namespace legacy { int s; }\nnamespace other { namespace w { int m; } }\n";
    assert_eq!(chain("chain-away", src, "legacy", "w"), Err(("other".into(), NotPlain::Parent)));
}

/// Openings in a linkage block (`pl-linkage`): the chain stops at the
/// linkage parent.
#[test]
fn plain_chain_linkage_parent() {
    let src = "extern \"C++\" { namespace legacy { namespace w { int m; } } }\n";
    assert_eq!(
        chain("chain-linkage", src, "legacy", "w"),
        Err(("legacy".into(), NotPlain::Parent))
    );
}

// ---------------------------------------------------------------------
// Placement (Kiln's `placement_admissible`), the probes' four shapes.

/// Each namespace-scope member (not a namespace, not a template
/// parameter) of the unit with its extent and Kiln's placement answers at
/// both ends: `name [lo,hi) lo:<answer> hi:<answer>`.
fn placements(unit: &Unit<'_>) -> Vec<String> {
    let ast = unit.ast();
    let sm = unit.sm();
    let mut out = Vec::new();
    let show = |r: Result<Placement, PlacementReason>| match r {
        Ok(p) => {
            let nm = |x: Option<DeclId>| x.map_or("-".to_owned(), |x| name(unit, x));
            format!("Ok({} {} {})", name(unit, p.opening), nm(p.prev), nm(p.next))
        }
        Err(e) => format!("Err({e:?})"),
    };
    for d in ast.decls.ids() {
        let n = ast.decls.get(d);
        if n.has(DeclFlags::IMPLICIT)
            || matches!(
                n.kind(),
                DeclKind::Namespace
                    | DeclKind::TemplateTypeParm
                    | DeclKind::NonTypeTemplateParm
                    | DeclKind::TemplateTemplateParm
            )
        {
            continue;
        }
        let Some(parent) = ast.decls.lexical_ctx(d) else { continue };
        if ast.decls.get(parent).kind() != DeclKind::Namespace {
            continue;
        }
        let Some(ext) = ast.decl_extents.get(d) else { continue };
        let (Some((f1, lo)), Some((f2, hi))) =
            (sm.offset_of(ext.full.lo), sm.offset_of(ext.full.hi))
        else {
            out.push(format!("{} macro extent", name(unit, d)));
            continue;
        };
        out.push(format!(
            "{} [{lo},{hi}) lo:{} hi:{}",
            name(unit, d),
            show(unit.placement_admissible(f1, lo)),
            show(unit.placement_admissible(f2, hi)),
        ));
    }
    out
}

const PL_BASIC_H: &str = "#ifndef H\n#define H\nnamespace legacy {\nint m1();\n// doc for s\nint s();   // trailing\nint m2(); int s3(); int m4();\n#define MID 1\nint s5();\n#ifdef A\nint s6();\n#endif\nnamespace a {\nint s2();\nint m3();\n}\ntemplate <class T> struct P {};\ntemplate <> struct P<int> {};\n/* block */ int s7(); /* after */\n}\n#endif\n";

/// `pl-basic`: every member boundary of a guarded header is admissible, in
/// its own opening; inside a comment, inside a member and on a directive
/// line are not.
#[test]
fn placement_pl_basic() {
    let files: &[(&str, &[u8])] =
        &[("h.h", PL_BASIC_H.as_bytes()), ("a.cpp", b"#include \"h.h\"\n")];
    let (members, points) = with_unit("pl-basic", files, "a.cpp", false, |unit| {
        let ast = unit.ast();
        let legacy = opening_ids(unit)[0];
        let kw = ast.namespace_def(legacy).unwrap().namespace_kw;
        let (h, _) = unit.sm().offset_of(kw).unwrap();
        assert_eq!(unit.sm().text(h), PL_BASIC_H);
        let at = |needle: &str, delta: i64| {
            let o = PL_BASIC_H.find(needle).unwrap() as i64 + delta;
            let r = unit.placement_admissible(h, o as u32);
            format!("{needle}{delta:+}: {:?}", r.map(|p| name(unit, p.opening)))
        };
        let points = vec![
            at("// doc for s", 3),
            at("// trailing", 0),
            at("// trailing", 11),
            at("int m2();", 4),
            at("#define MID", 0),
            at("#define MID", 3),
            at("int s6();", 0),
            at("/* block */", 0),
            at("/* block */", 4),
            at("/* after */", 11),
        ];
        (placements(unit), points)
    });
    assert_eq!(
        members,
        [
            "m1 [39,48) lo:Ok(legacy - m1) hi:Ok(legacy m1 s)",
            "s [62,70) lo:Ok(legacy m1 s) hi:Ok(legacy s m2)",
            "m2 [85,94) lo:Ok(legacy s m2) hi:Ok(legacy m2 s3)",
            "s3 [95,104) lo:Ok(legacy m2 s3) hi:Ok(legacy s3 m4)",
            "m4 [105,114) lo:Ok(legacy s3 m4) hi:Ok(legacy m4 s5)",
            "s5 [129,138) lo:Ok(legacy m4 s5) hi:Ok(legacy s5 a)",
            "s2 [179,188) lo:Ok(a - s2) hi:Ok(a s2 m3)",
            "m3 [189,198) lo:Ok(a s2 m3) hi:Ok(a m3 -)",
            "P [201,232) lo:Ok(legacy a P) hi:Ok(legacy P P)",
            "P [201,232) lo:Ok(legacy a P) hi:Ok(legacy P P)",
            "P [233,262) lo:Ok(legacy P P) hi:Ok(legacy P s7)",
            "s7 [275,284) lo:Ok(legacy P s7) hi:Ok(legacy s7 -)",
        ],
    );
    assert_eq!(
        points,
        [
            "// doc for s+3: Err(InsideComment)",
            "// trailing+0: Ok(\"legacy\")",
            "// trailing+11: Err(InsideComment)",
            "int m2();+4: Err(NotMemberBoundary)",
            "#define MID+0: Ok(\"legacy\")",
            "#define MID+3: Err(InsideDirective)",
            "int s6();+0: Err(SkippedGroup)",
            "/* block */+0: Ok(\"legacy\")",
            "/* block */+4: Err(InsideComment)",
            "/* after */+11: Ok(\"legacy\")",
        ],
    );
}

/// `pl-twice-unguarded`: a header read twice without a guard has more than
/// one instance at every offset.
#[test]
fn placement_pl_twice_unguarded() {
    let files: &[(&str, &[u8])] = &[
        ("u.h", b"namespace legacy {\nint m1();\nint s();\n}\n"),
        ("a.cpp", b"#include \"u.h\"\n#define legacy other\n#include \"u.h\"\n"),
    ];
    let got = with_unit("pl-twice-unguarded", files, "a.cpp", false, placements);
    assert_eq!(
        got,
        [
            "m1 [19,28) lo:Err(MultipleInstances) hi:Err(MultipleInstances)",
            "s [29,37) lo:Err(MultipleInstances) hi:Err(MultipleInstances)",
            "m1 [19,28) lo:Err(MultipleInstances) hi:Err(MultipleInstances)",
            "s [29,37) lo:Err(MultipleInstances) hi:Err(MultipleInstances)",
        ],
    );
}

/// `pl-linkage`: members of an opening in a linkage block, and a linkage
/// block in an opening.
#[test]
fn placement_pl_linkage() {
    let files: &[(&str, &[u8])] = &[(
        "a.cpp",
        b"extern \"C++\" {\nnamespace legacy {\nint m1();\nint s();\n}\n}\nnamespace legacy { extern \"C\" { int c1(); int c2(); } }\n",
    )];
    let got = with_unit("pl-linkage", files, "a.cpp", false, placements);
    assert_eq!(
        got,
        [
            "m1 [34,43) lo:Err(InsideLinkageOrExport) hi:Err(InsideLinkageOrExport)",
            "s [44,52) lo:Err(InsideLinkageOrExport) hi:Err(InsideLinkageOrExport)",
            " [76,110) lo:Ok(legacy - ) hi:Ok(legacy  -)",
        ],
    );
}

/// `pl-macro-member`: members written by a macro have macro extents; the
/// boundaries of the spelled ones are admissible.
#[test]
fn placement_pl_macro_member() {
    let files: &[(&str, &[u8])] = &[(
        "a.cpp",
        b"#define DECL(n) int n();\n#define TWO int t1(); int t2();\nnamespace legacy {\nint m1();\nDECL(s)\nTWO\nint m2();\n}\n",
    )];
    let got = with_unit("pl-macro-member", files, "a.cpp", false, placements);
    assert_eq!(
        got,
        [
            "m1 [76,85) lo:Ok(legacy - m1) hi:Ok(legacy m1 s)",
            "s macro extent",
            "t1 macro extent",
            "t2 macro extent",
            "m2 [98,107) lo:Ok(legacy t2 m2) hi:Ok(legacy m2 -)",
        ],
    );
}

/// A unit parsed without the preprocessing record: `NoRecord`.
#[test]
fn placement_without_a_record() {
    let parent = case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let tree =
        Tree::new(&parent, "k37-pl-norecord", &[("a.cpp", b"namespace legacy {\nint m1();\n}\n")])
            .unwrap();
    let obs = tree.observer("a.cpp", "c++20", &[]);
    let mut opts = ParseOptions::default();
    opts.written = true;
    let (_, r) = slip_kiln::parse_observer_with(&obs, Phase::Map, 0, opts, |unit| {
        let f = unit.main_file().unwrap();
        unit.placement_admissible(f, 19)
    })
    .unwrap();
    assert_eq!(r.unwrap(), Err(PlacementReason::NoRecord));
}

// ---------------------------------------------------------------------
// Variant probes of the class (WP-298 handback), both directions.

/// Headers that must not be plain: a GNU attribute after the name, an
/// empty macro standing for an attribute, a skipped group or
/// an `#include` between the name and the `{`, `inline` from a macro naming
/// the keyword pair, an opening in `extern "C"`.
#[test]
fn plain_variants_must_not_be_plain() {
    check(
        "var-not",
        concat!(
            "namespace l1 __attribute__((visibility(\"hidden\"))) { int a; }\n",
            "#define ATTR\nnamespace ATTR l4 { int d; }\n",
            "namespace l5\n#if 0\njunk\n#endif\n{ int e; }\n",
            "#define INS inline namespace\nINS l6 { int f; }\n",
            "extern \"C\" { namespace l7 { int g(); } }\n",
            "namespace l8 _Pragma(\"GCC diagnostic push\") { int h; }\n",
        ),
        &[
            "l1: not_plain:attrs written=plain",
            "l4: not_plain:not_spelled written=plain",
            "l5: not_plain:not_spelled written=plain",
            "l6: not_plain:inline written=inline",
            "l7: not_plain:parent written=plain",
            "l8: not_plain:not_spelled written=plain",
        ],
    );
    let got = with_unit(
        "var-not-include",
        &[("lb.h", b"{\n"), ("a.cpp", b"namespace l9\n#include \"lb.h\"\nint i; }\n")],
        "a.cpp",
        false,
        openings,
    );
    assert_eq!(got, ["l9: not_plain:not_spelled written=plain"]);
}

/// Headers that must be plain: newlines, comments and line splices
/// anywhere in the header (inside the keyword too), a byte-order mark, a
/// `#define` and a `_Pragma` in the body or before the keyword, a header
/// in a guarded file included in another opening, and a `}` followed by a
/// comment.
#[test]
fn plain_variants_must_be_plain() {
    check(
        "var-plain",
        concat!(
            "\u{feff}namespace p1\n{ int a; }\n",
            "namespace /*x*/ p2 //y\n { int b; } // after\n",
            "name\\\nspace p3 { int c; }\n",
            "namespace p4 {\n#define Q 1\n_Pragma(\"GCC diagnostic push\") int d; }\n",
            "_Pragma(\"GCC diagnostic pop\") namespace p5 { int e; }\n",
        ),
        &[
            "p1: plain written=plain",
            "p2: plain written=plain",
            "p3: plain written=plain",
            "p4: plain written=plain",
            "p5: plain written=plain",
        ],
    );
    let got = with_unit(
        "var-plain-header",
        &[
            ("h.h", b"#ifndef H\n#define H\nnamespace p6 { int f; }\n#endif\n"),
            ("a.cpp", b"namespace outer {\n#include \"h.h\"\n}\n"),
        ],
        "a.cpp",
        false,
        openings,
    );
    assert_eq!(got, ["outer: plain written=plain", "p6: plain written=plain"]);
}

/// Kiln WP-4533 accepts a standard attribute after a single-component
/// namespace name. The attribute prevents a plain opening while the
/// recorded spelling remains non-inline.
#[test]
fn standard_attribute_after_namespace_name_is_not_plain() {
    check(
        "attr-after-name",
        "namespace l2 [[deprecated]] { int b; }\n",
        &["l2: not_plain:attrs written=plain"],
    );
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

/// WP-4671 accepts cut-and-paste positions. At the class's actual position
/// the original opening is still legacy, so the member query cannot
/// project the in-place rename that Slip plans.
#[test]
fn wp323_member_owner_in_place_is_outside_the_paste_query() {
    use kiln_driver::{
        MemberDeclaratorForm, RequalReason, RequalSession, respell_member_declarator_admissible,
        respell_out_of_line_in_place,
    };
    use slip_kiln::kiln::ast::written_refs::RefRole;
    use slip_kiln::kiln::ast::{NewNs, NsCounterfactual, NsRef};

    let src = "using StringRef = int;
namespace legacy { struct X { StringRef get(); }; }
using namespace legacy;
StringRef X::get() { return 7; }
";
    with_unit("member-in-place", &[("a.cpp", src.as_bytes())], "a.cpp", false, |unit| {
        let ast = unit.ast();
        let sm = unit.sm();
        let pp = unit.pp_record().unwrap();
        let [opening] = opening_ids(unit).try_into().unwrap();
        let file = unit.main_file().unwrap();
        let offset = u32::try_from(src.find("get() {").unwrap()).unwrap();
        let (member, _) = ast
            .written_refs
            .iter()
            .find(|(_, row)| {
                row.role == RefRole::Redecl && sm.offset_of(row.range.lo) == Some((file, offset))
            })
            .unwrap();
        let definition = ast.written_refs.declared(member).unwrap();
        let owner = ast.decls.get(definition).ctx().unwrap();
        let owner_at = ast.decl_extent(owner).unwrap().full.lo;
        let name = ast.symbols().intern("mason");

        let session = RequalSession::new(ast, sm, pp, &NsCounterfactual::NONE);
        assert_eq!(
            respell_out_of_line_in_place(&session, member, &[opening], name),
            Err(RequalReason::UnsupportedForm),
        );

        let destination = NsRef::New(0);
        let cf = NsCounterfactual {
            new_ns: &[NewNs { parent: NsRef::Real(ast.tu), name, inline: false }],
            remove: &[(NsRef::Real(opening), owner)],
            add: &[(destination, owner)],
            ..NsCounterfactual::NONE
        };
        let places = [(owner, owner_at)];
        assert_eq!(
            RequalSession::with_placements(ast, sm, pp, &cf, &places).unwrap_err(),
            RequalReason::NoEvidence,
        );
        let unplaced = RequalSession::new(ast, sm, pp, &cf);
        assert_eq!(
            respell_member_declarator_admissible(
                &unplaced,
                member,
                0,
                destination,
                MemberDeclaratorForm::Unrooted,
            )
            .unwrap_err(),
            RequalReason::NoEvidence,
        );
    });
}

/// A namespace projection can name the correct owner and still fail at the
/// boundary between the return type and the newly rooted declarator.
#[test]
fn wp323_in_place_namespace_query_checks_the_root_boundary() {
    use slip_kiln::kiln::ast::NsCounterfactual;
    use slip_kiln::kiln::ast::written_refs::RefRole;
    use slip_kiln::kiln::requal::{RequalReason, RequalSession, respell_out_of_line_in_place};

    let src = "template<class T> struct Box { T n; };
using Value = int;
namespace legacy { namespace detail { Box<int> f(); Value g(); int h(); } }
using namespace legacy;
Box<int> detail::f() { return {7}; }
Value detail::g() { return 7; }
int detail::h() { return 7; }
";
    with_unit("namespace-root-boundary", &[("a.cpp", src.as_bytes())], "a.cpp", false, |unit| {
        let ast = unit.ast();
        let sm = unit.sm();
        let pp = unit.pp_record().unwrap();
        let [opening, _] = opening_ids(unit).try_into().unwrap();
        let file = unit.main_file().unwrap();
        let root = ast.symbols().intern("acme");
        let session = RequalSession::new(ast, sm, pp, &NsCounterfactual::NONE);
        for (name, expected) in [
            ("f() {", Err(RequalReason::QualifierGlues)),
            ("g() {", Err(RequalReason::QualifierGlues)),
            ("h() {", Ok(vec![root, ast.symbols().intern("detail")])),
        ] {
            let offset = u32::try_from(src.find(name).unwrap()).unwrap();
            let (id, _) = ast
                .written_refs
                .iter()
                .find(|(_, row)| {
                    row.role == RefRole::Redecl
                        && sm.offset_of(row.range.lo) == Some((file, offset))
                })
                .unwrap();
            assert_eq!(
                respell_out_of_line_in_place(&session, id, &[opening], root),
                expected,
                "{name}",
            );
        }
    });
}

#[test]
fn wp426_macro_opening_has_fates_and_member_boundaries_but_no_split_projection() {
    use slip_kiln::kiln::pp::Fate;
    use slip_kiln::kiln::requal::{OpeningWrapSegment, RequalReason, RequalSession, SplitSide};

    let macro_src =
        "#define OPEN namespace legacy {\n#define CLOSE }\nOPEN\nint keep;\nint move_me;\nCLOSE\n";
    let plain_src = "namespace legacy {\nint keep;\nint move_me;\n}\n";
    for (tag, source) in [("plain", plain_src), ("macro", macro_src)] {
        with_unit(tag, &[("a.cpp", source.as_bytes())], "a.cpp", false, |unit| {
            let ast = unit.ast();
            let sm = unit.sm();
            let pp = unit.pp_record().unwrap();
            let file = unit.main_file().unwrap();
            let def = ast.namespace_defs().next().unwrap();
            let name = def.name.unwrap();
            let dst = ast.symbols().intern("acme");

            if tag == "macro" {
                let body = slip_kiln::ranges::body_range(unit, name).unwrap().range;
                let fates: Vec<_> =
                    pp.fates(sm, sm.loc(body.file, body.lo)).map(|(_, fate)| fate).collect();
                assert_eq!(fates, [Fate::Delivered { at: name.lo }]);
            }

            let lo = u32::try_from(source.find("int move_me;").unwrap()).unwrap();
            let hi = lo + u32::try_from("int move_me;".len()).unwrap();
            for at in [lo, hi] {
                assert_eq!(unit.placement_admissible(file, at).unwrap().opening, def.decl);
            }

            let whole = RequalSession::with_retained_openings(ast, sm, pp, &[def.decl], dst, &[]);
            let lo = sm.loc(file, lo);
            let hi = sm.loc(file, hi);
            let opening = def.decl;
            let segments = [
                OpeningWrapSegment {
                    opening,
                    start: None,
                    end: Some(lo),
                    side: SplitSide::Retained,
                },
                OpeningWrapSegment {
                    opening,
                    start: Some(lo),
                    end: Some(hi),
                    side: SplitSide::Moved,
                },
                OpeningWrapSegment {
                    opening,
                    start: Some(hi),
                    end: None,
                    side: SplitSide::Retained,
                },
            ];
            let split =
                RequalSession::with_split_segments(ast, sm, pp, &[def.decl], &segments, dst, &[]);

            if tag == "macro" {
                let whole = whole.err().expect("macro header currently lacks a certificate");
                let split = split.err().expect("macro braces currently lack a certificate");
                eprintln!("whole={whole:?} split={split:?}");
                assert_eq!(whole, RequalReason::InsideMacroInvocation);
                assert_eq!(split.reason, RequalReason::InsideMacroInvocation);
                assert_eq!(split.boundary, Some(def.lbrace));
            } else {
                assert!(whole.is_ok(), "plain whole: {:?}", whole.err());
                assert!(split.is_ok(), "plain split: {:?}", split.err());
            }
        });
    }
}
