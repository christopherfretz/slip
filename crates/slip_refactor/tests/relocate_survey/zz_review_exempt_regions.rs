//! Review probe: Kiln's DeclOrder drops an exempt region whose two ends
//! project to one macro expansion (lo == hi as TU positions). The survey
//! guards only collapsed class bodies; an enum-base collapses the same
//! way (so can a trailing requires-clause). A using-directive in such a
//! region then has a positive `contains` answer and a DeclId smaller than
//! the declaration whose locus precedes it, so the witness is dropped.
//! Expected: the same witness as the plain-source twin, or incomplete.

use slip_kiln::ParseOptions;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::exact_map::is_before_in_tu;
use slip_kiln::kiln::ast::written_refs::RefRole;
use slip_model::migrate::{FACT_KIND_OWNED_REFS, OwnedRefsFact};

use super::SurveyFixture;

/// A missing kind-29 row reads as a complete fact naming no unit.
fn owned_refs(survey: &SurveyFixture, observer: usize, file: &str) -> OwnedRefsFact {
    survey
        .row_payload(observer, file, FACT_KIND_OWNED_REFS)
        .map(|payload| OwnedRefsFact::from_bytes(&payload).unwrap())
        .unwrap_or(OwnedRefsFact { incomplete: false, units: Vec::new() })
}

fn read_kiln<T: Send>(survey: &SurveyFixture, read: impl FnOnce(&Unit<'_>) -> T + Send) -> T {
    let observer = survey.tree.observer("main.cpp", "c++20", &[]);
    let mut options = ParseOptions::default();
    options.pp_record = true;
    options.written = true;
    let (_, result) =
        slip_kiln::parse_observer_with(&observer, slip_model::Phase::Map, 0, options, read)
            .unwrap();
    result.unwrap()
}

fn survey(name: &str, files: &[(&str, &str)]) -> SurveyFixture {
    let mut all = vec![("api.h", "namespace legacy { namespace detail {} }\n")];
    all.extend_from_slice(files);
    SurveyFixture::build(name, &all, &[("main.cpp", &[])], false)
}

const ENUM_BODY: &str = "enum E : decltype([] { using namespace legacy::detail; return 0; }()) {};";

fn check(name: &str, macro_body: &str, witness_name: &str, unit_name: &str) {
    // The witness must be the plain twin's, or the fact incomplete.
    // Plain source: positions order the two, and the witness is found.
    let plain = survey(
        &format!("{name}-plain"),
        &[
            ("use.h", &format!("namespace legacy::detail {{ {macro_body} }}\n")),
            ("main.cpp", "#include \"api.h\"\n#include \"use.h\"\n"),
        ],
    );
    let plain_fact = owned_refs(&plain, 0, "use.h");
    eprintln!("{name} plain: {plain_fact:?}");
    assert!(!plain_fact.incomplete && plain_fact.units.len() == 1, "{name}: {plain_fact:?}");
    let witness = plain_fact.units[0];

    // The same declaration with its name from a macro argument.
    let body = macro_body.replacen(&format!(" {witness_name}"), " NAME", 1);
    let mac = survey(
        &format!("{name}-macro"),
        &[
            ("mac.h", &format!("#define M(NAME) namespace legacy::detail {{ {body} }}\n")),
            ("use.h", &format!("M({witness_name})\n")),
            ("main.cpp", "#include \"api.h\"\n#include \"mac.h\"\n#include \"use.h\"\n"),
        ],
    );
    read_kiln(&mac, |unit| {
        let ast = unit.ast();
        let sm = unit.sm();
        let order = ast.decl_order(sm);
        let row =
            ast.written_refs.iter().find(|(_, r)| r.role == RefRole::UsingDirective).unwrap().1;
        let use_decl = row.enclosing.unwrap();
        let decl = ast
            .decls
            .ids()
            .filter(|&d| {
                let n = slip_digest::display_name(ast, d);
                n.starts_with(unit_name)
            })
            .collect::<Vec<_>>();
        for &d in &decl {
            let at = ast.decls.get(d).loc();
            eprintln!(
                "{name}: decl {d:?} {:?} contains={} use {use_decl:?} contains={} before={} after={}",
                ast.decls.get(d).kind(),
                order.contains(d),
                order.contains(use_decl),
                is_before_in_tu(sm, at, row.range.lo),
                is_before_in_tu(sm, row.range.lo, at),
            );
        }
        eprintln!("{name}: violations {:?}", ast.decl_order_violations(sm));
    });
    let facts: Vec<_> = ["mac.h", "use.h"].map(|file| (file, owned_refs(&mac, 0, file))).into();
    eprintln!("{name} macro: {facts:?}");
    for (file, fact) in facts {
        assert!(
            fact.incomplete || fact.units == vec![witness],
            "{name}: {file}: witness dropped: {fact:?}"
        );
    }
}

#[test]
fn zz_review_witness_in_collapsed_enum_base() {
    check("enum-base", ENUM_BODY, "E", "legacy::detail::E");
}

