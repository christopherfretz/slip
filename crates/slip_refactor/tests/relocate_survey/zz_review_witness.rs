//! Review probes: namespace witnesses whose order Kiln cannot decide.
//! Spec `spec/migrate.md` §2.2 kind 29: when Kiln cannot order the first
//! keyed declaration relative to a using-directive or alias, the fact is
//! incomplete. A complete fact must carry a witness that precedes the use.

use slip_kiln::kiln::ast::exact_map::is_before_in_tu;
use slip_kiln::kiln::ast::written_refs::RefRole;
use slip_model::migrate::{FACT_KIND_OWNED_REFS, OwnedRefsFact};

use super::SurveyFixture;

fn fact(survey: &SurveyFixture, file: &str) -> Option<OwnedRefsFact> {
    survey
        .row_payload(0, file, FACT_KIND_OWNED_REFS)
        .map(|p| OwnedRefsFact::from_bytes(&p).unwrap())
}

fn build(name: &str, macros: &str, uses: &str) -> SurveyFixture {
    SurveyFixture::build(
        name,
        &[
            ("api.h", "namespace legacy { namespace detail {} }\n"),
            ("mac.h", macros),
            ("use.h", uses),
            ("main.cpp", "#include \"api.h\"\n#include \"mac.h\"\n#include \"use.h\"\n"),
        ],
        &[("main.cpp", &[])],
        false,
    )
}

/// Prints Kiln's order of each keyed `legacy::detail` declaration relative
/// to the first using-directive / alias row.
fn orders(survey: &SurveyFixture, role: RefRole) -> Vec<(String, bool, bool)> {
    let observer = survey.tree.observer("main.cpp", "c++20", &[]);
    let mut options = slip_kiln::ParseOptions::default();
    options.pp_record = true;
    options.written = true;
    let (_, result) = slip_kiln::parse_observer_with(
        &observer,
        slip_model::Phase::Map,
        0,
        options,
        |unit: &slip_kiln::Unit<'_>| {
            let ast = unit.ast();
            let sm = unit.sm();
            let row = ast.written_refs.iter().find(|(_, row)| row.role == role).unwrap().1;
            let ns = ast.resolve_alias(row.entity.unwrap());
            let mut openings: Vec<_> = ast.redecls_of(ns).collect();
            let mut decls = Vec::new();
            while let Some(o) = openings.pop() {
                for d in ast.members(o) {
                    if ast.decls.get(d).kind() == slip_kiln::kiln::ast::decl::DeclKind::Namespace {
                        openings.push(d);
                    }
                    decls.push(d);
                }
            }
            decls
                .into_iter()
                .map(|d| {
                    let at = ast.decls.get(d).loc();
                    (
                        slip_digest::display_name(ast, d),
                        is_before_in_tu(sm, at, row.range.lo)
                            || sm.same_entry_distance(at, row.range.lo).is_some_and(|x| x != 0),
                        is_before_in_tu(sm, row.range.lo, at)
                            || sm.same_entry_distance(row.range.lo, at).is_some_and(|x| x != 0),
                    )
                })
                .collect::<Vec<_>>()
        },
    )
    .unwrap();
    result.unwrap()
}

/// The first keyed declaration in token order (`f`, a macro argument inside a
/// nested namespace) is unordered with the directive and with `g` (body
/// tokens). `g` follows the directive. The reader visits nested openings last,
/// so it picks `g`, finds it after the use and records no witness: a complete
/// fact that drops the witness `f`, instead of marking the files incomplete.
#[test]
fn zz_review_unordered_first_in_nested_opening() {
    let survey = build(
        "zz-nested-first",
        "#define M(decl) namespace legacy::detail { namespace in { decl } \
         using namespace legacy::detail; int g(); }\n",
        "M(int f();)\n",
    );
    eprintln!("orders (name, decl<use, use<decl): {:?}", orders(&survey, RefRole::UsingDirective));
    let facts: Vec<_> = ["mac.h", "use.h"].map(|file| (file, fact(&survey, file))).into();
    eprintln!("facts: {facts:?}");
    for (file, got) in facts {
        let complete_without_witness =
            got.as_ref().is_none_or(|f| !f.incomplete && f.units.is_empty());
        assert!(!complete_without_witness, "{file}: witness dropped silently: {got:?}");
    }
}

/// The directive is the macro argument and the declaration a body token
/// written before it: unordered or ordered, the fact must be incomplete or
/// carry `f`.
#[test]
fn zz_review_directive_in_argument_declaration_in_body() {
    let survey = build(
        "zz-directive-arg",
        "#define WRAP(u) namespace legacy::detail { int f(); } u\n",
        "WRAP(using namespace legacy::detail;)\n",
    );
    eprintln!("orders: {:?}", orders(&survey, RefRole::UsingDirective));
    let got = fact(&survey, "use.h");
    eprintln!("use.h: {got:?}");
    let got = got.expect("use.h: no kind-29 fact");
    assert!(got.incomplete || !got.units.is_empty(), "{got:?}");
}

/// Two macros invoked from one outer macro: the declaration is the outer
/// argument, the directive a body token of the inner `USE`.
#[test]
fn zz_review_separate_macros_inside_one_outer_invocation() {
    let survey = build(
        "zz-outer-both",
        "#define OPEN(decl) namespace legacy::detail { decl }\n\
         #define USE() using namespace legacy::detail;\n\
         #define BOTH(decl) OPEN(decl) USE()\n",
        "BOTH(int f();)\n",
    );
    eprintln!("orders: {:?}", orders(&survey, RefRole::UsingDirective));
    let got = fact(&survey, "use.h");
    eprintln!("use.h: {got:?}");
    let got = got.expect("use.h: no kind-29 fact");
    assert!(got.incomplete || !got.units.is_empty(), "{got:?}");
}

/// Control for `zz_review_unordered_first_in_nested_opening`: the same shape
/// without the later `g`. The only candidate `f` is unordered with the use,
/// and the F1 fix marks both files incomplete.
#[test]
fn zz_review_nested_opening_control_without_later_declaration() {
    let survey = build(
        "zz-nested-control",
        "#define M(decl) namespace legacy::detail { namespace in { decl } \
         using namespace legacy::detail; }\n",
        "M(int f();)\n",
    );
    let facts: Vec<_> = ["mac.h", "use.h"].map(|file| (file, fact(&survey, file))).into();
    eprintln!("facts: {facts:?}");
    for (file, got) in facts {
        assert!(got.is_some_and(|f| f.incomplete), "{file}");
    }
}
