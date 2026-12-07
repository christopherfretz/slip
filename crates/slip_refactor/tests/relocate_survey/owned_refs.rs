use std::collections::BTreeSet;

use slip_kiln::ParseOptions;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::written_refs::{RefRole, SubstKind, SubstOutcome};
use slip_kiln::kiln::source::ExpansionKind;
use slip_model::Digest;
use slip_model::migrate::{
    FACT_KIND_OWNED_REFS, FACT_KIND_OWNERSHIP, OwnedRefsFact, OwnershipFact, local_unit_key,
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
    let survey = SurveyFixture::build(
        "owned-refs-spec-miss",
        &[
            (
                "api.h",
                "#define M(T) typename T::X\nstruct A { using X = int; };\n\
                 template <class T> int f(M(T) *, M(T) *) { return 0; }\n",
            ),
            ("main.cpp", "#include \"api.h\"\nint u = f<A>(nullptr, nullptr);\n"),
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
            assert_eq!((expansion.line, expansion.col), (3, 26));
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
    for name in ["legacy::run()", "legacy::Aggregate"] {
        assert!(fact.units.contains(&unit(&survey, 0, "api.h", name)), "{name}: {fact:?}");
    }
    assert!(owned_refs(&survey, 0, "api.h").units.contains(&unit(
        &survey,
        0,
        "api.h",
        "legacy::Base"
    )));
}
