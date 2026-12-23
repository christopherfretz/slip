use std::collections::{BTreeMap, BTreeSet};

use slip_kiln::ParseOptions;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::exact_map::is_before_in_tu;
use slip_kiln::kiln::ast::written_refs::{
    REF_INEXACT, RefRole, SubstKind, SubstOutcome, range_fault,
};
use slip_kiln::kiln::source::ExpansionKind;
use slip_model::Digest;
use slip_model::migrate::{
    FACT_KIND_MEMBERS, FACT_KIND_OWNED_REFS, FACT_KIND_OWNERSHIP, FACT_KIND_PRIMARIES, MembersFact,
    OwnedRefsFact, OwnershipFact, PrimariesFact, local_unit_key,
};

use super::SurveyFixture;

fn owned_refs(survey: &SurveyFixture, observer: usize, file: &str) -> OwnedRefsFact {
    let payload = survey
        .row_payload(observer, file, FACT_KIND_OWNED_REFS)
        .unwrap_or_else(|| panic!("missing kind 29 owned_refs for `{file}`"));
    OwnedRefsFact::from_bytes(&payload).unwrap()
}

fn unit(survey: &SurveyFixture, observer: usize, file: &str, name: &str) -> Digest {
    let found: BTreeSet<_> = survey
        .root_entities(observer, file)
        .entities
        .iter()
        .filter(|entity| entity.name == name)
        .map(|entity| entity.unit)
        .collect();
    assert_eq!(found.len(), 1, "expected one unit for {name} in {file}: {found:?}");
    *found.first().unwrap()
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

#[test]
fn wp331_owned_refs_keeps_the_first_namespace_witness_at_the_use() {
    let survey = SurveyFixture::build(
        "owned-refs-namespace-witness",
        &[
            ("before.h", "namespace legacy { namespace bare {} namespace detail {} }\n"),
            ("witness.h", "namespace legacy::detail { int first(); int second(); }\n"),
            ("early.h", "namespace early = legacy::bare;\n"),
            ("directive.h", "using namespace legacy::detail;\n"),
            ("alias.h", "namespace late = legacy::detail;\n"),
            ("after.h", "namespace legacy::bare { int too_late(); }\n"),
            (
                "main.cpp",
                "#include \"before.h\"\n#include \"early.h\"\n#include \"witness.h\"\n\
                 #include \"directive.h\"\n#include \"alias.h\"\n#include \"after.h\"\n",
            ),
        ],
        &[("main.cpp", &[])],
        false,
    );
    let witness = unit(&survey, 0, "witness.h", "legacy::detail::first()");
    for file in ["directive.h", "alias.h"] {
        assert_eq!(
            owned_refs(&survey, 0, file),
            OwnedRefsFact { incomplete: false, units: vec![witness] },
            "{file}"
        );
    }
    assert_eq!(survey.row_payload(0, "early.h", FACT_KIND_OWNED_REFS), None);
}

#[test]
fn wp333_owned_refs_uses_only_certified_order_for_macro_namespace_witnesses() {
    for (name, macros, uses, role, source_ordered) in [
        (
            "same-macro",
            "#define OPEN_AND_USE(decl) namespace legacy::detail { decl } using namespace legacy::detail;\n",
            "OPEN_AND_USE(int f();)\n",
            RefRole::UsingDirective,
            false,
        ),
        (
            "nested-macro",
            "#define OPEN_AND_USE(decl) namespace legacy::detail { decl } using namespace legacy::detail;\n\
             #define OUTER(decl) OPEN_AND_USE(decl)\n",
            "OUTER(int f();)\n",
            RefRole::UsingDirective,
            false,
        ),
        (
            "separate-macros",
            "#define OPEN(decl) namespace legacy::detail { decl }\n\
             #define USE() using namespace legacy::detail;\n",
            "OPEN(int f();)\nUSE()\n",
            RefRole::UsingDirective,
            true,
        ),
        (
            "namespace-alias",
            "#define OPEN_AND_ALIAS(decl) namespace legacy::detail { decl } namespace alias = legacy::detail;\n",
            "OPEN_AND_ALIAS(int f();)\n",
            RefRole::NamespaceAlias,
            false,
        ),
    ] {
        let survey = SurveyFixture::build(
            name,
            &[
                ("api.h", "namespace legacy { namespace detail {} }\n"),
                ("mac.h", macros),
                ("use.h", uses),
                ("main.cpp", "#include \"api.h\"\n#include \"mac.h\"\n#include \"use.h\"\n"),
            ],
            &[("main.cpp", &[])],
            false,
        );
        read_kiln(&survey, |unit| {
            let ast = unit.ast();
            let sm = unit.sm();
            let row = ast.written_refs.iter().find(|(_, row)| row.role == role).unwrap().1;
            let namespace = ast.resolve_alias(row.entity.unwrap());
            let decl = ast
                .redecls_of(namespace)
                .flat_map(|opening| ast.members(opening))
                .find(|&decl| slip_digest::display_name(ast, decl) == "legacy::detail::f()")
                .unwrap();
            let decl_at = ast.decls.get(decl).loc();
            assert_ne!(decl_at, row.range.lo, "{name}");
            assert_eq!(sm.same_entry_distance(decl_at, row.range.lo), None, "{name}");
            assert_eq!(sm.same_entry_distance(row.range.lo, decl_at), None, "{name}");
            assert_eq!(is_before_in_tu(sm, decl_at, row.range.lo), source_ordered, "{name}");
            assert!(!is_before_in_tu(sm, row.range.lo, decl_at), "{name}");
            assert_eq!(
                sm.expansion_loc(decl_at) == sm.expansion_loc(row.range.lo),
                !source_ordered
            );
            assert_eq!(row.flags & REF_INEXACT, 0, "{name}");
            assert_eq!(range_fault(sm, row.range), None, "{name}");
            assert!(ast.written_refs.spec_misses().is_empty(), "{name}");
        });
        let expected = if source_ordered {
            let witness = unit(&survey, 0, "use.h", "legacy::detail::f()");
            OwnedRefsFact { incomplete: false, units: vec![witness] }
        } else {
            OwnedRefsFact { incomplete: true, units: vec![] }
        };
        for file in ["mac.h", "use.h"] {
            assert_eq!(owned_refs(&survey, 0, file), expected, "{name}: {file}");
        }
    }
}

#[test]
fn wp333_owned_refs_keeps_the_witness_when_kiln_orders_one_macro_body_entry() {
    let survey = macro_witness_survey(
        "one-macro-body-entry",
        "#define M() namespace legacy::detail { int f(); } using namespace legacy::detail;\n",
        "M()\n",
    );
    read_kiln(&survey, |unit| {
        let ast = unit.ast();
        let sm = unit.sm();
        let use_row =
            ast.written_refs.iter().find(|(_, r)| r.role == RefRole::UsingDirective).unwrap().1;
        let decl = ast
            .decls
            .ids()
            .find(|&d| slip_digest::display_name(ast, d) == "legacy::detail::f()")
            .unwrap();
        let decl_at = ast.decls.get(decl).loc();
        assert_eq!(sm.expansion_loc(decl_at), sm.expansion_loc(use_row.range.lo));
        assert!(sm.same_entry_distance(decl_at, use_row.range.lo).is_some_and(|n| n > 0));
        assert_eq!(sm.same_entry_distance(use_row.range.lo, decl_at), None);
    });
    let witness = unit(&survey, 0, "use.h", "legacy::detail::f()");
    for file in ["mac.h", "use.h"] {
        assert_eq!(
            owned_refs(&survey, 0, file),
            OwnedRefsFact { incomplete: false, units: vec![witness] },
            "{file}"
        );
    }
}

fn assert_unordered_macro_witness(survey: &SurveyFixture, name: &str) {
    for file in ["mac.h", "use.h"] {
        let payload = survey
            .row_payload(0, file, FACT_KIND_OWNED_REFS)
            .unwrap_or_else(|| panic!("{name}: missing kind 29 owned_refs for `{file}`"));
        let fact = OwnedRefsFact::from_bytes(&payload).unwrap();
        assert!(fact.incomplete, "{name}: {file}: {fact:?}");
    }
}

#[test]
fn wp333_owned_refs_does_not_lose_an_earlier_nested_macro_witness() {
    for (name, macros, uses) in [
        (
            "nested-first",
            "#define M(decl) namespace legacy::detail { namespace in { decl } \
             using namespace legacy::detail; int g(); }\n",
            "M(int f();)\n",
        ),
        (
            "two-arguments",
            "#define M(a, b) namespace legacy::detail { namespace in { a } \
             using namespace legacy::detail; b }\n",
            "M(int f();, int g();)\n",
        ),
        (
            "distinct-inner-macros",
            "#define USE() using namespace legacy::detail;\n\
             #define M(decl) namespace legacy::detail { namespace in { decl } USE() int g(); }\n",
            "M(int f();)\n",
        ),
        (
            "three-openings-alias",
            "#define M(decl) namespace legacy::detail { namespace in { namespace deep { decl } } \
             namespace alias = legacy::detail; int g(); }\n",
            "M(int f();)\n",
        ),
        (
            "two-candidates",
            "#define M2(a, b) namespace legacy::detail { b a } using namespace legacy::detail;\n",
            "M2(int f();, int g();)\n",
        ),
        (
            "linkage-wrapper",
            "#define M(decl) namespace legacy::detail { extern \"C++\" { decl } } \
             using namespace legacy::detail;\n",
            "M(int f();)\n",
        ),
    ] {
        let survey = macro_witness_survey(name, macros, uses);
        assert_unordered_macro_witness(&survey, name);
    }
}

#[test]
fn wp333_owned_refs_requires_evidence_in_late_parsed_macro_regions() {
    for (name, body, witness) in [
        (
            "enum-base",
            "enum NAME : decltype([] { using namespace legacy::detail; return 0; }()) {};",
            "E",
        ),
        (
            "trailing-requires",
            // The constrained template may lack a digest key. The ordinary
            // overload gives an independently keyed candidate in the same expansion.
            "template <class T> void NAME(T) requires requires { \
             [] { using namespace legacy::detail; }; }; int NAME();",
            "f",
        ),
        (
            "nested-class",
            "struct NAME { struct In { void m() { using namespace legacy::detail; } }; };",
            "S",
        ),
        (
            "default-argument",
            "int NAME(int x = [] { using namespace legacy::detail; return 0; }());",
            "f",
        ),
    ] {
        let macros = format!("#define M(NAME) namespace legacy::detail {{ {body} }}\n");
        let uses = format!("M({witness})\n");
        let survey = macro_witness_survey(name, &macros, &uses);
        assert_unordered_macro_witness(&survey, name);

        if matches!(name, "enum-base" | "default-argument") {
            let body = body.replace("NAME", witness);
            let uses = format!("namespace legacy::detail {{ {body} }}\n");
            let plain = macro_witness_survey(&format!("{name}-plain"), "", &uses);
            let name =
                if name == "enum-base" { "legacy::detail::E" } else { "legacy::detail::f(int)" };
            let witness = unit(&plain, 0, "use.h", name);
            // The plain default-argument control currently gets this witness
            // by source position. Kiln locus_order will answer no witness
            // there because the use lies inside that very declaration.
            assert_eq!(
                owned_refs(&plain, 0, "use.h"),
                OwnedRefsFact { incomplete: false, units: vec![witness] },
                "{name}"
            );
        }
    }
}

#[test]
fn wp333_owned_refs_requires_evidence_at_a_macro_class_close() {
    let close = "#define CLOSE(N) void m() { using namespace legacy::detail; } }; int N(); }\n";
    let mixed = macro_witness_survey(
        "class-close-from-macro",
        close,
        "namespace legacy::detail { struct S { CLOSE(f)\n",
    );
    let witness = unit(&mixed, 0, "use.h", "legacy::detail::S");
    for file in ["mac.h", "use.h"] {
        // The plain class head directly precedes both the use and the
        // competing declaration, even though the macro closes the class.
        assert_eq!(
            owned_refs(&mixed, 0, file),
            OwnedRefsFact { incomplete: false, units: vec![witness] },
            "{file}"
        );
    }

    let both = format!("{close}#define OPEN(N) namespace legacy::detail {{ struct N {{ CLOSE(f)\n");
    let survey = macro_witness_survey("class-open-and-close-in-expansion", &both, "OPEN(S)\n");
    assert_unordered_macro_witness(&survey, "class-open-and-close-in-expansion");
}

#[test]
fn wp333_owned_refs_marks_a_macro_witness_unordered_at_a_late_parsed_use() {
    for (name, close_in_macro, close_after_macro) in
        [("real-closing-brace", "", "};\n"), ("macro-closing-brace", "};", "")]
    {
        let macros = format!(
            "#define M(decl) namespace legacy::detail {{ namespace in {{ decl }} }} \
             struct C {{ void run() {{ using namespace legacy::detail; }} {close_in_macro}\n"
        );
        let uses =
            format!("M(int f();)\n{close_after_macro}namespace legacy::detail {{ int g(); }}\n");
        let survey = macro_witness_survey(name, &macros, &uses);
        read_kiln(&survey, |unit| {
            let ast = unit.ast();
            let sm = unit.sm();
            let row =
                ast.written_refs.iter().find(|(_, r)| r.role == RefRole::UsingDirective).unwrap().1;
            let first = ast
                .decls
                .ids()
                .find(|&d| slip_digest::display_name(ast, d) == "legacy::detail::in::f()")
                .unwrap();
            let first_at = ast.decls.get(first).loc();
            assert!(!is_before_in_tu(sm, first_at, row.range.lo));
            assert!(!is_before_in_tu(sm, row.range.lo, first_at));
            assert_eq!(sm.same_entry_distance(first_at, row.range.lo), None);
        });
        for file in ["mac.h", "use.h"] {
            assert_eq!(
                owned_refs(&survey, 0, file),
                OwnedRefsFact { incomplete: true, units: vec![] },
                "{name}: {file}"
            );
        }
    }
}

fn macro_witness_survey(name: &str, macros: &str, uses: &str) -> SurveyFixture {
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

#[test]
fn wp331_owned_refs_files_macro_body_and_argument_at_spelling_and_expansion() {
    let survey = SurveyFixture::build(
        "owned-refs-macros",
        &[
            (
                "api.h",
                "namespace legacy { int in_body(); int in_argument(); int ordinary();\n\
                 int in_owned_only(); int in_readonly_only(); }\n",
            ),
            ("macro-body.h", "#define FROM_BODY() legacy::in_body()\n"),
            ("macro-argument.h", "#define FROM_ARGUMENT() PASS(legacy::in_argument())\n"),
            ("macro-owned.h", "#define FROM_OWNED() legacy::in_owned_only()\n"),
            (
                "dep/readonly.h",
                "#define FROM_READONLY() legacy::in_readonly_only()\n\
                 inline int readonly() { return legacy::ordinary() + FROM_OWNED(); }\n",
            ),
            (
                "main.cpp",
                "#include \"api.h\"\n#include \"macro-body.h\"\n#include \"macro-argument.h\"\n\
                 #include \"macro-owned.h\"\n#include \"dep/readonly.h\"\n#define PASS(x) x\n\
                 int run() { return FROM_BODY() + FROM_ARGUMENT() + FROM_READONLY()\n\
                 + legacy::ordinary(); }\n",
            ),
        ],
        &[("main.cpp", &[])],
        false,
    );
    let body = unit(&survey, 0, "api.h", "legacy::in_body()");
    let argument = unit(&survey, 0, "api.h", "legacy::in_argument()");
    let owned_only = unit(&survey, 0, "api.h", "legacy::in_owned_only()");
    let readonly_only = unit(&survey, 0, "api.h", "legacy::in_readonly_only()");
    read_kiln(&survey, |unit| {
        let ast = unit.ast();
        let expansion_of = |name| {
            ast.written_refs.iter().find_map(|(_, row)| {
                let entity = row.entity?;
                (row.role == RefRole::Expr && slip_digest::display_name(ast, entity) == name)
                    .then(|| unit.sm().expansion_info(row.range.lo).map(|info| info.kind))
                    .flatten()
            })
        };
        assert!(matches!(expansion_of("legacy::in_body()"), Some(ExpansionKind::Macro { .. })));
        assert_eq!(expansion_of("legacy::in_argument()"), Some(ExpansionKind::MacroArg));
    });
    assert_eq!(owned_refs(&survey, 0, "macro-body.h").units, [body]);
    assert_eq!(owned_refs(&survey, 0, "macro-argument.h").units, [argument]);
    assert_eq!(owned_refs(&survey, 0, "macro-owned.h").units, [owned_only]);
    let expanded = owned_refs(&survey, 0, "main.cpp");
    assert!(expanded.units.contains(&argument), "macro argument expansion must be filed");
    assert!(expanded.units.contains(&body), "macro body expansion must be filed");
    assert!(expanded.units.contains(&readonly_only), "read-only spelling still has an owned use");
    assert!(!expanded.units.contains(&owned_only), "the owned body expands in the dependency");
    assert_eq!(expanded.units.len(), 4, "macro paths and the plain call, deduplicated");
    assert_eq!(survey.row_payload(0, "dep/readonly.h", FACT_KIND_OWNED_REFS), None);
}

#[test]
fn wp331_owned_refs_uses_local_unit_ids_and_counts_kind_29_bytes() {
    let survey = SurveyFixture::build(
        "owned-refs-tu-local",
        &[
            ("a.cpp", "namespace legacy { static int f() { return 1; } }\n#include \"use.h\"\n"),
            ("b.cpp", "namespace legacy { static int f() { return 2; } }\n#include \"use.h\"\n"),
            ("use.h", "inline int run() { return legacy::f(); }\n"),
        ],
        &[("a.cpp", &[]), ("b.cpp", &[])],
        false,
    );
    let mut ids = BTreeSet::new();
    for (i, file) in ["a.cpp", "b.cpp"].into_iter().enumerate() {
        let payload = survey.row_payload(i, file, FACT_KIND_OWNERSHIP).unwrap();
        let owned = OwnershipFact::from_bytes(&payload).unwrap();
        assert_eq!(owned.local.len(), 1);
        let decl_file = survey.tree.root().join(file);
        let id = local_unit_key(&owned.local[0].key, decl_file.as_os_str().as_encoded_bytes());
        assert_eq!(owned_refs(&survey, i, "use.h").units, [id]);
        ids.insert(id);

        let exact_sum = survey.extracted[i]
            .blobs
            .values()
            .filter_map(|(blob, _)| blob.row(FACT_KIND_OWNED_REFS))
            .map(|bytes| u64::try_from(bytes.len()).unwrap())
            .sum::<u64>();
        assert_eq!(survey.extracted[i].owned_refs_bytes, exact_sum);
        assert!(exact_sum >= 34);
    }
    assert_eq!(ids.len(), 2);
}

#[test]
fn wp331_owned_refs_marks_a_spec_miss_without_a_named_unit() {
    // Since Kiln WP-4477, `f(M(T) *, M(T) *)` has a row per macro-spelled
    // `T::X`. The miss is pinned at the declarator Kiln still misses
    // (Kiln's `fail_closed_hole_after_outer_event` cell), spelled through
    // the same macro.
    let survey = SurveyFixture::build(
        "owned-refs-spec-miss",
        &[
            (
                "api.h",
                "#define M(T) typename T::X\nstruct A { using X = int; };\n\
                 template <class T> int f(void (*(*cb)(int (*q[sizeof(M(T))])(int)))(M(T))) \
                 { return 0; }\n",
            ),
            ("main.cpp", "#include \"api.h\"\nint u = f<A>(nullptr);\n"),
        ],
        &[("main.cpp", &[])],
        false,
    );
    super::check_clang_syntax(survey.tree.root(), "main.cpp", &[]);
    read_kiln(&survey, |unit| {
        let ast = unit.ast();
        let sm = unit.sm();
        let misses = ast.written_refs.spec_misses();
        assert_eq!(misses.len(), 2);
        for kind in [DeclKind::FunctionTemplate, DeclKind::Function] {
            let miss = misses.iter().find(|miss| ast.decls.get(miss.spec).kind() == kind).unwrap();
            let spelling = sm.line_col(sm.spelling_loc(miss.at)).unwrap();
            let expansion = sm.line_col(sm.expansion_loc(miss.at)).unwrap();
            assert!(sm.file_name(spelling.file).ends_with("/api.h"));
            assert_eq!(spelling.file, expansion.file);
            assert_eq!((spelling.line, spelling.col), (1, 26));
            assert_eq!((expansion.line, expansion.col), (3, 69));
        }
    });
    assert_eq!(owned_refs(&survey, 0, "api.h"), OwnedRefsFact { incomplete: true, units: vec![] });
    assert_eq!(survey.row_payload(0, "main.cpp", FACT_KIND_OWNED_REFS), None);
}

#[test]
fn wp336_owned_refs_complete_failed_deduction_has_no_spec_miss() {
    // Kiln WP-4670 PR4 accounts for this reached lookup with a Failed
    // Deduction key. It used to publish a raw SpecMiss at the member name.
    let survey = SurveyFixture::build(
        "owned-refs-deduction-key",
        &[
            ("api.h", "template<class T> auto size(T t) -> decltype(t.size());\nint size(...);\n"),
            ("main.cpp", "#include \"api.h\"\nint run() { return size(1); }\n"),
        ],
        &[("main.cpp", &[])],
        false,
    );
    super::check_clang_syntax(survey.tree.root(), "main.cpp", &[]);
    read_kiln(&survey, |unit| {
        let ast = unit.ast();
        let refs = &ast.written_refs;
        assert!(refs.spec_misses().is_empty());
        let keys: Vec<_> = refs.subst_keys().collect();
        let [(id, key)] = keys.as_slice() else { panic!("expected one Deduction key: {keys:?}") };
        assert_eq!(key.kind, SubstKind::Deduction);
        assert_eq!(key.outcome, SubstOutcome::Failed);
        assert_eq!(ast.decls.get(key.template).kind(), DeclKind::FunctionTemplate);
        assert_eq!(key.unaccounted(), Some(0));
        assert_eq!(refs.subst_misses(*id), 0);
        assert_eq!(refs.subst_rows(*id).len(), 1);
        let fail = refs.subst_fail(*id).expect("recorded deduction failure");
        assert_eq!(fail.reason.spelling(), "sema_member_reference_struct_union");
        let entry = refs.get(fail.entry.expect("failed member lookup"));
        assert_eq!(entry.role, RefRole::Member);
        let sm = unit.sm();
        let at = sm.line_col(entry.range.lo).unwrap();
        assert!(sm.file_name(at.file).ends_with("/api.h"));
        assert_eq!((at.line, at.col), (1, 48));
    });
    for file in ["api.h", "main.cpp"] {
        assert_eq!(survey.row_payload(0, file, FACT_KIND_OWNED_REFS), None);
    }
}

#[test]
fn wp333_owned_refs_marks_inexact_written_operator_names() {
    for (name, spelling, incomplete) in [
        ("reordered-macro-arguments", "OP(+, operator)", true),
        ("nested-reordered-macro-arguments", "NEST(+, operator)", true),
        ("direct-operator-name", "operator+", false),
    ] {
        let use_header = format!(
            "inline int u() {{ return legacy::{spelling}(legacy::S{{}}, legacy::S{{}}); }}\n"
        );
        let survey = SurveyFixture::build(
            name,
            &[
                (
                    "api.h",
                    "namespace legacy { struct S {}; int operator+(S, S); }\n\
                     #define OP(x, y) y x\n#define NEST(x, y) OP(x, y)\n",
                ),
                ("use.h", &use_header),
                ("main.cpp", "#include \"api.h\"\n#include \"use.h\"\n"),
            ],
            &[("main.cpp", &[])],
            false,
        );
        read_kiln(&survey, |unit| {
            let ast = unit.ast();
            let refs = &ast.written_refs;
            let (_, row) = refs
                .iter()
                .find(|(_, row)| {
                    row.entity.is_some_and(|decl| {
                        slip_digest::display_name(ast, decl)
                            == "legacy::operator+(legacy::S, legacy::S)"
                    })
                })
                .unwrap();
            assert_eq!(row.flags & REF_INEXACT != 0, incomplete, "{name}");
            assert_eq!(range_fault(unit.sm(), row.range), None, "{name}");
            assert!(refs.spec_misses().is_empty(), "{name}");
        });
        let fact = owned_refs(&survey, 0, "use.h");
        assert_eq!(fact.incomplete, incomplete, "{name}");
        let operator = unit(&survey, 0, "api.h", "legacy::operator+(legacy::S, legacy::S)");
        assert!(fact.units.contains(&operator), "{name}: {fact:?}");
    }
}

#[test]
fn wp331_owned_refs_keeps_dependent_candidates_and_the_using_shadow_owner() {
    let survey = SurveyFixture::build(
        "owned-refs-found-set",
        &[
            (
                "api.h",
                "namespace dependency { int shadowed(int); }\n\
                 namespace legacy {\n\
                 int choose(int); int choose(long);\n\
                 using dependency::shadowed;\n\
                 }\nusing namespace legacy;\n",
            ),
            ("dependent.h", "template<class T> int use(T v) { return choose(v); }\n"),
            ("shadow.h", "inline int use_shadow() { return shadowed(1); }\n"),
            ("main.cpp", "#include \"api.h\"\n#include \"dependent.h\"\n#include \"shadow.h\"\n"),
        ],
        &[("main.cpp", &[])],
        false,
    );
    let mut candidates = vec![
        unit(&survey, 0, "api.h", "legacy::choose(int)"),
        unit(&survey, 0, "api.h", "legacy::choose(long)"),
    ];
    candidates.sort_unstable();
    assert_eq!(owned_refs(&survey, 0, "dependent.h").units, candidates);

    let shadow = survey
        .root_entities(0, "api.h")
        .entities
        .into_iter()
        .find(|entity| entity.ident == b"shadowed")
        .expect("the using declaration has a unit")
        .unit;
    assert_eq!(owned_refs(&survey, 0, "shadow.h").units, [shadow]);
}

#[test]
fn wp331_owned_refs_keeps_every_overload_named_by_each_using_declarator() {
    let survey = SurveyFixture::build(
        "owned-refs-using-overloads",
        &[
            ("api.h", "namespace legacy { int f(int); int f(long); int only(); }\n"),
            ("first.h", "using legacy::f;\n"),
            ("repeat.h", "using legacy::f;\n"),
            ("one.h", "using legacy::only;\n"),
            (
                "main.cpp",
                "#include \"api.h\"\n#include \"first.h\"\n#include \"repeat.h\"\n#include \"one.h\"\n",
            ),
        ],
        &[("main.cpp", &[])],
        false,
    );
    let mut overloads = vec![
        unit(&survey, 0, "api.h", "legacy::f(int)"),
        unit(&survey, 0, "api.h", "legacy::f(long)"),
    ];
    overloads.sort_unstable();
    assert_eq!(owned_refs(&survey, 0, "first.h").units, overloads);
    assert_eq!(owned_refs(&survey, 0, "repeat.h").units, overloads);
    assert_eq!(
        owned_refs(&survey, 0, "one.h").units,
        [unit(&survey, 0, "api.h", "legacy::only()")]
    );
}

#[test]
fn wp331_owned_refs_accepts_every_recorded_reference_role() {
    let survey = SurveyFixture::build(
        "owned-refs-roles",
        &[
            (
                "api.h",
                r#"namespace legacy {
struct Base {};
struct Aggregate { int field; };
struct Derived : Base { int m; Derived() : Base(), m(1) {} };
template<class T> struct Box {};
template<class T> concept Accepts = true;
int run();
int operator+(Aggregate, Aggregate);
int operator""_wr(unsigned long long);
}
"#,
            ),
            (
                "use.h",
                r#"using namespace legacy;
namespace alias = legacy;
using legacy::run;
using legacy::operator""_wr;
struct legacy::Aggregate* elaborated;
struct FriendUse { friend struct legacy::Aggregate; };
template<> struct legacy::Box<int> {};
template<template<class> class> struct TemplateArg {};
TemplateArg<legacy::Box> use_template;
template<legacy::Accepts T> void use_concept();
int legacy::run() {
    legacy::Aggregate value = {.field = 1};
    goto label;
    label: return value.field + (value + value) + 1_wr;
}
"#,
            ),
            ("main.cpp", "#include \"api.h\"\n#include \"use.h\"\n"),
        ],
        &[("main.cpp", &[])],
        false,
    );
    let roles = read_kiln(&survey, |unit| {
        unit.ast().written_refs.iter().map(|(_, row)| row.role).collect::<Vec<_>>()
    });
    let missing: Vec<_> = RefRole::ALL.into_iter().filter(|role| !roles.contains(role)).collect();
    assert_eq!(missing, [], "fixture must exercise every role");

    let fact = owned_refs(&survey, 0, "use.h");
    for name in [
        "legacy::run()",
        "legacy::Aggregate",
        "legacy::operator+(legacy::Aggregate, legacy::Aggregate)",
        "legacy::Accepts",
    ] {
        assert!(fact.units.contains(&unit(&survey, 0, "api.h", name)), "{name}: {fact:?}");
    }
    assert!(owned_refs(&survey, 0, "api.h").units.contains(&unit(
        &survey,
        0,
        "api.h",
        "legacy::Base"
    )));
}

/// WP-580: the file of a `using enum` names the enumeration that holds the
/// enumerators it introduces, also when it writes an alias outside the root.
#[test]
fn wp580_owned_refs_of_a_using_enum_is_the_enumeration() {
    let survey = SurveyFixture::build(
        "owned-refs-using-enum",
        &[
            ("api.h", "namespace legacy { enum class E { a, b }; }\n"),
            ("alias.h", "using Alias = legacy::E;\n"),
            ("direct.h", "namespace one { using enum legacy::E; }\n"),
            ("through.h", "namespace two { using enum Alias; }\n"),
            (
                "main.cpp",
                "#include \"api.h\"\n#include \"alias.h\"\n#include \"direct.h\"\n#include \"through.h\"\n",
            ),
        ],
        &[("main.cpp", &[])],
        false,
    );
    let enumeration = unit(&survey, 0, "api.h", "legacy::E");
    for file in ["direct.h", "through.h"] {
        assert_eq!(
            owned_refs(&survey, 0, file),
            OwnedRefsFact { incomplete: false, units: vec![enumeration] },
            "{file}"
        );
    }
}

/// The units that the owned `file` writes in its openings of the root.
fn written(survey: &SurveyFixture, file: &str) -> Vec<Digest> {
    let payload = survey.row_payload(0, file, FACT_KIND_MEMBERS).unwrap();
    let openings = MembersFact::from_bytes(&payload).unwrap().openings;
    let members = openings.iter().flat_map(|opening| opening.members.iter().map(|m| m.key));
    let texts = openings.iter().flat_map(|opening| &opening.unnamed);
    members.chain(texts.filter(|u| !u.introduced()).map(|u| u.key)).collect()
}

const FORMS: &str = "#pragma once\n\
    namespace third {\n\
    inline int k(int) { return 7; }\n\
    struct T { int v; };\n\
    template <int N> struct V { int v = N; };\n\
    enum class E { a = 7 };\n\
    }\n\
    namespace legacy {\n\
    using third::k; using third::T; using third::V; using enum third::E;\n\
    namespace al = third;\n\
    extern \"C\" inline int ck(int) { return 7; }\n\
    inline int own(int) { return 7; }\n\
    }\n";

/// WP-625 (`spec/migrate.md` section 2.2, kind 29; C++20): a unit that only
/// read-only files declare is no unit the file asks to keep. Each of these had
/// no other row, and the fold took it for an owned unit nothing accounts for.
#[test]
fn wp625_owned_refs_lists_no_unit_that_only_a_read_only_file_writes() {
    let uses = [
        ("function.h", "inline int u0() { return legacy::k(7); }\n"),
        ("type.h", "inline int u1() { return legacy::T{7}.v; }\n"),
        ("template.h", "inline int u2() { return legacy::V<7>{}.v; }\n"),
        ("enumerator.h", "inline int u3() { return static_cast<int>(legacy::a); }\n"),
        ("alias.h", "inline int u4() { return legacy::al::k(7); }\n"),
        ("c_linkage.h", "inline int u5() { return legacy::ck(7); }\n"),
        ("own.h", "inline int u6() { return legacy::own(7); }\n"),
        ("several.h", "inline int u7() { using namespace legacy; return k(T{7}.v); }\n"),
    ];
    let main =
        uses.iter().fold(String::new(), |main, (file, _)| main + "#include \"" + file + "\"\n");
    let main = format!("#include \"dep/api.h\"\n{main}");
    let mut files = vec![("dep/api.h", FORMS), ("main.cpp", main.as_str())];
    files.extend(uses);
    let survey = SurveyFixture::build("owned-refs-read-only", &files, &[("main.cpp", &[])], false);
    for (file, _) in uses {
        assert_eq!(survey.row_payload(0, file, FACT_KIND_OWNED_REFS), None, "{file}");
    }
}

/// WP-625 (`spec/migrate.md` section 2.2, kind 29; C++20): a unit that an owned
/// file writes too is listed, whichever file comes first.
#[test]
fn wp625_owned_refs_lists_a_unit_that_an_owned_file_writes_too() {
    for (tag, declaration, name) in [
        ("using", "using third::k;", "k(7)"),
        ("using-enum", "using enum third::E;", "a"),
        ("alias", "namespace al = third;", "al::k(7)"),
        ("c-linkage", "extern \"C\" int ck(int);", "ck(7)"),
        ("function", "int own(int);", "own(7)"),
    ] {
        let both =
            format!("#pragma once\n#include \"dep/api.h\"\nnamespace legacy {{ {declaration} }}\n");
        let user = format!("inline auto u() {{ return legacy::{name}; }}\n");
        let survey = SurveyFixture::build(
            &format!("owned-refs-both-{tag}"),
            &[
                ("dep/api.h", FORMS),
                ("both.h", &both),
                ("use.h", &user),
                ("main.cpp", "#include \"both.h\"\n#include \"use.h\"\n"),
            ],
            &[("main.cpp", &[])],
            false,
        );
        let listed = owned_refs(&survey, 0, "use.h");
        assert_eq!((listed.incomplete, listed.units.len()), (false, 1), "{tag}");
        assert!(written(&survey, "both.h").contains(&listed.units[0]), "{tag}");
    }
}

/// WP-625 (`spec/migrate.md` section 2.2, WJ3; C++20): a class is tied to a
/// friend under the root, and to none outside it.
#[test]
fn wp625_a_class_is_tied_to_a_friend_under_the_root_only() {
    let text = "struct Gl {}; template <int> struct Arg {}; int gf();\n\
        namespace other { struct Gl {}; }\n\
        namespace acme { struct Dest {}; }\n\
        namespace { struct Hidden {}; }\n\
        auto closure = [] { return 0; };\n\
        namespace legacy {\n\
        namespace in { struct In {}; }\n\
        struct Beside {}; template <int> struct Pattern {}; using A = Gl; using B = Beside;\n\
        using in::In; using C = other::Gl; using D = acme::Dest;\n\
        struct O0 { friend Gl; }; struct O1 { friend struct Arg<4>; }; struct O2 { friend C; };\n\
        struct O3 { friend D; }; struct O4 { friend Hidden; }; struct O5 { friend A; };\n\
        struct O6 { friend decltype(closure); }; template <class T> struct O7 { friend Gl; };\n\
        struct O8 { struct N { friend Gl; }; }; template <class T> struct O9 { friend T; };\n\
        inline int user() { return sizeof(O9<Gl>) + sizeof(O7<int>); }\n\
        struct U0 { friend In; }; struct U1 { friend Beside; }; struct U2 { friend B; };\n\
        struct U3 { friend struct Pattern<4>; }; struct U4 { friend struct First; };\n\
        struct First {}; namespace in { struct U5 { friend Beside; }; }\n\
        }\n";
    let survey = SurveyFixture::build(
        "friend-ties-root",
        &[("main.cpp", text)],
        &[("main.cpp", &[])],
        false,
    );
    let owned = survey.row_payload(0, "main.cpp", FACT_KIND_OWNERSHIP).unwrap();
    let names: BTreeMap<Digest, String> = OwnershipFact::from_bytes(&owned)
        .unwrap()
        .entities
        .into_iter()
        .map(|entity| (entity.key, entity.name))
        .collect();
    let links = survey.row_payload(0, "main.cpp", FACT_KIND_PRIMARIES).unwrap();
    let ties: BTreeSet<(String, String)> = PrimariesFact::from_bytes(&links)
        .unwrap()
        .links
        .iter()
        .map(|link| {
            let name = |key| names.get(&key).cloned().unwrap_or_else(|| format!("{key}"));
            (name(link.dependent), name(link.primary))
        })
        // Not a specialization's link to its template, or a using-declaration's to its name.
        .filter(|(friend, class)| !friend.starts_with(class.as_str()) && class != "legacy::In")
        .collect();
    let expected = [
        ("legacy::in::In", "legacy::U0"),
        ("legacy::Beside", "legacy::U1"),
        ("legacy::Beside", "legacy::U2"),
        ("legacy::Pattern", "legacy::U3"),
        ("legacy::First", "legacy::U4"),
        ("legacy::Beside", "legacy::in::U5"),
    ];
    let expected = expected.map(|(friend, class)| (friend.to_owned(), class.to_owned()));
    assert_eq!(ties, BTreeSet::from(expected));
}
