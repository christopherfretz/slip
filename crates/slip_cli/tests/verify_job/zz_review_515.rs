//! Review probes for the witnessed-nomination comparison. Each case keeps the
//! fully advertised import of `wp515` and adds one route or use shape.
use super::*;
use slip_model::{
    hash::content_digest,
    migrate::MigrateRule,
    overlay::{Content, Overlay, OverlayFile, OverlaySpan},
};

fn case(tag: &str, body: &str, route: &str) -> Shard {
    case_with(tag, "using namespace legacy;", body, route, false)
}

fn case_with(tag: &str, directive: &str, body: &str, route: &str, touch_directive: bool) -> Shard {
    let before = "namespace legacy { constexpr int choose(long){return 1;} }\n";
    let moved = "namespace acme { constexpr int choose(long){return 1;} }\n";
    let after = format!("{moved}namespace legacy {{ using ::acme::choose; }}\n");
    let source = format!(
        "#include \"resident.h\"\n#include \"def.h\"\n#include \"route.h\"\n{directive}\n{body}\n"
    );
    let t = Tree::new(
        tag,
        &[
            ("a.cpp", &source),
            ("resident.h", "namespace acme {constexpr int choose(int){return 2;}}\n"),
            ("def.h", before),
            ("route.h", route),
        ],
    );
    let observer = t.observer();
    let map = t.map(&observer);
    assert_eq!(map.outcome.status, Status::Ok);
    t.store.publish_blob(after.as_bytes()).unwrap();
    let content = |s: &str| Content { size: s.len() as u64, content: content_digest(s.as_bytes()) };
    let mut overlay = Overlay {
        edits: Digest([1; 32]),
        files: vec![OverlayFile {
            path: bytes(&t.subject.join("def.h")),
            pre: content(before),
            post: content(&after),
            spans: vec![
                OverlaySpan { pre_lo: 10, pre_hi: 16, post_lo: 10, post_hi: 14 },
                OverlaySpan {
                    pre_lo: before.len() as u64,
                    pre_hi: before.len() as u64,
                    post_lo: moved.len() as u64,
                    post_hi: after.len() as u64,
                },
            ],
        }],
        spellings: vec![],
        heads: vec![],
        spelling_roles: vec![],
        residue: vec![],
    };
    if touch_directive {
        // An applied span over the directive that rewrites it to the same
        // text: the directive is no longer unchanged text of the run.
        t.store.publish_blob(source.as_bytes()).unwrap();
        let lo = source.find(directive).unwrap() as u64;
        let hi = lo + directive.len() as u64;
        overlay.files.insert(0, OverlayFile {
            path: bytes(&t.subject.join("a.cpp")),
            pre: content(&source),
            post: content(&source),
            spans: vec![OverlaySpan { pre_lo: lo, pre_hi: hi, post_lo: lo, post_hi: hi }],
        });
        overlay.files.sort_by(|a, b| a.path.cmp(&b.path));
    }
    overlay.validate().unwrap();
    let image = Image::overlay(content_id(&overlay.to_bytes()).unwrap(), overlay.into());
    let verify = |created| {
        let rule = MigrateRule::parse("acme", "legacy").unwrap().to_key_rule();
        let mut params = t.params(
            Declared::new(vec![rule], vec![], created, vec![])
                .unwrap()
                .with_files(Some(t.files(&["resident.h"]))),
        );
        params.image = image.clone();
        t.verify_with(&observer, &params).unwrap()
    };
    let strict = verify(vec![]);
    let mut keys: Vec<_> = strict
        .verdict
        .as_ref()
        .unwrap()
        .findings
        .iter()
        .filter(|f| {
            f.kind == FindingKind::Added
                && (f.name.contains("<using ") || f.name.contains("<shadow "))
        })
        .map(|f| f.key.unwrap())
        .collect();
    keys.sort_unstable();
    assert_eq!(keys.len(), 3, "{:?}", strict.verdict);
    verify(keys)
}

/// Pre-image f<int>(1) calls legacy::choose(long) (1); the post-image adds
/// acme::choose(int) through the alias and f<int>(1) returns 2.
#[test]
fn zz_review_515_instantiated_dependent_call_refuses() {
    let s = case(
        "zz515-inst",
        "template<class T>int f(T t){return choose(t);} int g=f(1);",
        "",
    );
    assert!(s.by_outcome.is_none(), "{:?}", s.by_outcome);
    eprintln!("ZZ inst verdict: {:?}", s.verdict.as_ref().map(|v| (&v.kind, v.findings.iter().map(|f| f.name.clone()).collect::<Vec<_>>())));
}

/// A using-enum declaration between the directive and the entity.
#[test]
fn zz_review_515_using_enum_on_the_route_refuses() {
    let s = case(
        "zz515-uenum",
        "int a=choose(1L); int c=(int)e1;",
        "namespace misc { enum class E { e1 }; } namespace legacy { using enum misc::E; }\n",
    );
    eprintln!("ZZ uenum verdict: {:?}", s.verdict.as_ref().map(|v| (&v.kind, v.findings.iter().map(|f| f.name.clone()).collect::<Vec<_>>())));
    assert!(s.by_outcome.is_none(), "{:?}", s.by_outcome);
}

/// A second, unchanged using-directive for the destination in the reader.
/// The image is correct (choose(1L) keeps the long overload); report only.
#[test]
fn zz_review_515_two_directives_naming_both_sides_report() {
    let s = case("zz515-both", "using namespace acme; int a=choose(1L);", "");
    eprintln!(
        "ZZ both by_outcome={} verdict: {:?}",
        s.by_outcome.is_some(),
        s.verdict.as_ref().map(|v| (&v.kind, v.findings.iter().map(|f| f.name.clone()).collect::<Vec<_>>()))
    );
}

/// The ADL route: acme::S converts to long only; the post-image reaches
/// the moved choose(long) both through the alias and by ADL into acme.
#[test]
fn zz_review_515_adl_and_directive_together_report() {
    let s = case(
        "zz515-adl",
        "int a=choose(acme::S{});",
        "namespace acme { struct S { constexpr operator long() const {return 0;} }; }\n",
    );
    eprintln!(
        "ZZ adl by_outcome={} verdict: {:?}",
        s.by_outcome.is_some(),
        s.verdict.as_ref().map(|v| (&v.kind, v.findings.iter().map(|f| f.name.clone()).collect::<Vec<_>>()))
    );
}

/// Kills a mutant that drops the "directive changed" check (witness.rs).
#[test]
fn zz_review_515_directive_inside_an_applied_span_refuses() {
    let s = case_with("zz515-dirspan", "using namespace legacy;", "int a=choose(1L);", "", true);
    eprintln!("ZZ dirspan by_outcome={} verdict: {:?}", s.by_outcome.is_some(), s.verdict.as_ref().map(|v| (&v.kind, v.findings.iter().map(|f| f.name.clone()).collect::<Vec<_>>())));
    assert!(s.by_outcome.is_none(), "{:?}", s.by_outcome);
}

/// Kills a mutant that drops `x.path != [d]` (nominations.rs): an
/// UNSELECTED candidate reached through a second, transitive directive.
#[test]
fn zz_review_515_unselected_candidate_through_a_transitive_directive_refuses() {
    let s = case(
        "zz515-transunsel",
        "int a=choose(1L);",
        "namespace misc { constexpr int choose(char){return 9;} } namespace legacy { using namespace misc; }\n",
    );
    eprintln!("ZZ transunsel by_outcome={} verdict: {:?}", s.by_outcome.is_some(), s.verdict.as_ref().map(|v| (&v.kind, v.findings.iter().map(|f| f.name.clone()).collect::<Vec<_>>())));
    assert!(s.by_outcome.is_none(), "{:?}", s.by_outcome);
}

/// Kills a mutant that drops the namespace-alias check on the directive's
/// own introduction (nominations.rs `declaration`).
#[test]
fn zz_review_515_directive_through_a_namespace_alias_refuses() {
    let s = case_with(
        "zz515-nsalias",
        "namespace shortname = legacy; using namespace shortname;",
        "int a=choose(1L);",
        "",
        false,
    );
    eprintln!("ZZ nsalias by_outcome={} verdict: {:?}", s.by_outcome.is_some(), s.verdict.as_ref().map(|v| (&v.kind, v.findings.iter().map(|f| f.name.clone()).collect::<Vec<_>>())));
    assert!(s.by_outcome.is_none(), "{:?}", s.by_outcome);
}

/// Probes the qualifier-step check on a using-declaration's introduction
/// (nominations.rs `declaration`): the written using reaches its entity
/// through an inline namespace step.
#[test]
fn zz_review_515_using_through_an_inline_qualifier_step_refuses() {
    let s = case(
        "zz515-inlineq",
        "int a=choose(1L); int c=stay();",
        "namespace misc { inline namespace v1 { int stay(); } } namespace legacy { using misc::stay; }\n",
    );
    eprintln!("ZZ inlineq by_outcome={} verdict: {:?}", s.by_outcome.is_some(), s.verdict.as_ref().map(|v| (&v.kind, v.findings.iter().map(|f| f.name.clone()).collect::<Vec<_>>())));
    assert!(s.by_outcome.is_none(), "{:?}", s.by_outcome);
}

/// Probes the directive-step check on a using-declaration's introduction
/// (nominations.rs `declaration`, `route_udirs`): `hub::stay` is found in
/// `hub` only through `using namespace misc;`.
#[test]
fn zz_review_515_using_whose_qualifier_lookup_crosses_a_directive_refuses() {
    let s = case(
        "zz515-udirq",
        "int a=choose(1L); int c=stay();",
        "namespace misc { int stay(); } namespace hub { using namespace misc; } namespace legacy { using hub::stay; }\n",
    );
    eprintln!("ZZ udirq by_outcome={} verdict: {:?}", s.by_outcome.is_some(), s.verdict.as_ref().map(|v| (&v.kind, v.findings.iter().map(|f| f.name.clone()).collect::<Vec<_>>())));
    assert!(s.by_outcome.is_none(), "{:?}", s.by_outcome);
}
