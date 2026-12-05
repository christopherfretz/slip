//! Review 298 probes (not for landing as is): P-open against Kiln's records.
//! Each test prints what Kiln answers; the assertions are the reviewer's
//! expectation of a sound P-open.

mod common;

use slip_kiln::ParseOptions;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::decl::DeclFlags;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::types::TypeNames;
use slip_kiln::openings::{WrittenInline, plain_chain, plain_opening, written_inline};
use slip_kiln::tree::Tree;
use slip_model::Phase;

fn with_unit<R: Send>(
    tag: &str,
    files: &[(&str, &[u8])],
    main: &str,
    f: impl FnOnce(&Unit<'_>) -> R + Send,
) -> (u64, String, R) {
    let tree = Tree::new(&common::work_root(), &format!("zz298-{tag}"), files).unwrap();
    let obs = tree.observer(main, "c++20", &[]);
    let mut opts = ParseOptions::default();
    opts.pp_record = true;
    opts.written = true;
    let (shard, r) = slip_kiln::parse_observer_with(&obs, Phase::Map, 0, opts, f).unwrap();
    (shard.outcome.errors, shard.outcome.message.clone(), r.unwrap())
}

fn name(unit: &Unit<'_>, d: DeclId) -> String {
    let mut s = String::new();
    unit.ast().write_decl_name(d, false, &mut s);
    s
}

fn openings(unit: &Unit<'_>) -> Vec<String> {
    let ast = unit.ast();
    ast.namespace_defs()
        .filter(|def| !ast.decls.get(def.decl).has(DeclFlags::IMPLICIT))
        .map(|def| {
            let p = match plain_opening(unit, def.decl) {
                Ok(_) => "plain".to_owned(),
                Err(why) => why.note(),
            };
            let w = match written_inline(ast, def.decl) {
                Some(WrittenInline::Inline) => "inline",
                Some(WrittenInline::Plain) => "plain",
                None => "none",
            };
            let ent = ast.decls.namespace(def.decl).is_some_and(|n| n.is_inline());
            format!("{}: {p} written={w} entity_inline={ent}", name(unit, def.decl))
        })
        .collect()
}

fn show(tag: &str, files: &[(&str, &[u8])]) -> (u64, Vec<String>) {
    let (errors, msg, got) = with_unit(tag, files, "a.cpp", openings);
    eprintln!("ZZ {tag}: errors={errors} msg={msg:?}\n  {}", got.join("\n  "));
    (errors, got)
}

fn one(tag: &str, src: &str) -> (u64, Vec<String>) {
    show(tag, &[("a.cpp", src.as_bytes())])
}

/// `__inline` and `__inline__` are `inline` to clang (an inline namespace).
#[test]
fn zz_gnu_inline_spellings() {
    let (e, got) = one(
        "gnu-inline",
        "__inline namespace v { int x = 1; }\nint y = x;\nnamespace w { __inline__ namespace u { int z = 2; } }\nint q = w::z;\n",
    );
    assert_eq!(e, 0);
    assert!(got.iter().all(|l| !l.starts_with("v: plain") && !l.starts_with("u: plain")), "{got:?}");
}

/// Openings written in a macro's arguments.
#[test]
fn zz_macro_argument_openings() {
    let (e, got) = one(
        "macro-arg",
        "#define ID(...) __VA_ARGS__\nID(namespace m1 { int a; })\nnamespace m2 { int b; ID(})\nnamespace m3 ID({) int c; }\n",
    );
    assert_eq!(e, 0);
    assert!(got.iter().all(|l| !l.contains(": plain ")), "{got:?}");
}

/// Attribute spellings: `__attribute`, digraph `<:<:`, empty `[[]]` after the
/// name, `extern "C++" namespace` (no braces).
#[test]
fn zz_attribute_spellings() {
    let (_, got) = one(
        "attr-spell",
        "namespace __attribute((visibility(\"hidden\"))) m3 { int a; }\nnamespace <:<:deprecated:>:> m4 { int a; }\nextern \"C++\" namespace m5 { int a; }\nnamespace [[]] m7 { int a; }\n",
    );
    assert!(got.iter().all(|l| !l.contains(": plain ")), "{got:?}");
}

/// `#line` and a null directive between the name and the `{`.
#[test]
fn zz_line_directive_in_head() {
    let (_, got) =
        one("line-dir", "namespace m1\n#line 40\n{ int a; }\nnamespace m2\n#\n{ int b; }\n");
    assert!(got.iter().all(|l| !l.contains(": plain ")), "{got:?}");
}

/// The `{` and the `}` in one file but two inclusion instances of it
/// (kills the `same_entry_distance` check of `split`).
#[test]
fn zz_braces_in_two_instances_of_one_file() {
    let x = "#ifndef FIRST\n#define FIRST\nnamespace m16 {\nint a;\n#else\nint b;\n}\n#endif\n";
    let (e, got) = show(
        "two-instances",
        &[("x.h", x.as_bytes()), ("a.cpp", b"#include \"x.h\"\n#include \"x.h\"\n")],
    );
    assert_eq!(e, 0);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].starts_with("m16: not_plain:split"), "{got:?}");
}

/// A grandparent linkage block or export: the immediate parent is a
/// namespace, so the inner opening reads plain (design question, not
/// necessarily a defect).
#[test]
fn zz_grandparent_linkage() {
    let (_, got) = one(
        "gp-linkage",
        "extern \"C\" { namespace outer { namespace m5 { void f(); void g(); } } }\n",
    );
    let (_, _, chain) = with_unit(
        "gp-linkage-chain",
        &[("a.cpp", b"extern \"C\" { namespace outer { namespace m5 { void f(); void g(); } } }\n")],
        "a.cpp",
        |unit| {
            let ast = unit.ast();
            let ids: Vec<DeclId> = ast
                .namespace_defs()
                .filter(|d| !ast.decls.get(d.decl).has(DeclFlags::IMPLICIT))
                .map(|d| d.decl)
                .collect();
            let m5 = ids[1];
            (
                format!("{:?}", plain_chain(unit, m5, m5).map(|c| c.len())),
                format!("{:?}", plain_chain(unit, ids[0], m5).map(|c| c.len())),
            )
        },
    );
    eprintln!("ZZ gp-linkage got={got:?} chain={chain:?}");
}

/// A nested-name opening with an attribute on a later component (clang
/// rejects); and `inline` before a nested-name definition.
#[test]
fn zz_nested_attr_component() {
    let (e, got) = one("nested-attr", "namespace a::b [[deprecated]] { int m; }\n");
    eprintln!("ZZ nested-attr errors={e} {got:?}");
    let (e, got) = one("nested-attr2", "namespace [[deprecated]] a::b { int m; }\n");
    eprintln!("ZZ nested-attr2 errors={e} {got:?}");
}
