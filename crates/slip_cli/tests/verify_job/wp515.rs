//! WP-515. Verify a fully advertised import independently of what a repair
//! can offer. Look up the three exempted keys in a separate strict run.
use super::*;
use slip_model::{
    hash::content_digest,
    migrate::MigrateRule,
    overlay::{Content, Overlay, OverlayFile, OverlaySpan},
};

fn twin(tag: &str, body: &str) -> Shard {
    with_route(tag, body, "", "")
}

fn with_route(tag: &str, body: &str, old: &str, new: &str) -> Shard {
    overlay_case(tag, body, old, new, None, true)
}

fn overlay_case(
    tag: &str,
    body: &str,
    old: &str,
    new: &str,
    rewritten: Option<&str>,
    with_spans: bool,
) -> Shard {
    let before = "namespace legacy { constexpr int choose(long){return 1;} }\n";
    let moved = "namespace acme { constexpr int choose(long){return 1;} }\n";
    let after = format!("{moved}namespace legacy {{ using ::acme::choose; }}\n");
    let source = format!(
        "#include \"resident.h\"\n#include \"def.h\"\n#include \"route.h\"\nusing namespace legacy;\n{body}\n"
    );
    let t = Tree::new(
        tag,
        &[
            ("a.cpp", &source),
            ("resident.h", "namespace acme {constexpr int choose(int){return 2;}}\n"),
            ("def.h", before),
            ("route.h", old),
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
    if let Some(text) = rewritten {
        // Same bytes, but the run replaced them. Neither the directive nor
        // a use in an applied span counts as unchanged text.
        t.store.publish_blob(source.as_bytes()).unwrap();
        let lo = source.find(text).unwrap() as u64;
        let hi = lo + text.len() as u64;
        overlay.files.insert(
            0,
            OverlayFile {
                path: bytes(&t.subject.join("a.cpp")),
                pre: content(&source),
                post: content(&source),
                spans: vec![OverlaySpan { pre_lo: lo, pre_hi: hi, post_lo: lo, post_hi: hi }],
            },
        );
    }
    if old != new {
        t.store.publish_blob(new.as_bytes()).unwrap();
        overlay.files.push(OverlayFile {
            path: bytes(&t.subject.join("route.h")),
            pre: content(old),
            post: content(new),
            spans: vec![OverlaySpan {
                pre_lo: 0,
                pre_hi: old.len() as u64,
                post_lo: 0,
                post_hi: new.len() as u64,
            }],
        });
    }
    if !with_spans {
        // A legacy overlay has no applied spans on *any* file. A mixed
        // overlay would stop at the byte-coverage guard before comparison.
        for file in &mut overlay.files {
            file.spans.clear();
        }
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
    verify(created_keys(&strict))
}

fn created_keys(strict: &Shard) -> Vec<Digest> {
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
    keys
}

#[test]
fn wp515_unchanged_callee_advertises_one_widened_candidate_set() {
    let s = twin("wp515-good", "int a=choose(1L);");
    let tier = s.by_outcome.as_ref().unwrap_or_else(|| panic!("{:?}", s.verdict));
    let [pair] = tier.nominations.as_slice() else { panic!("{tier:?}") };
    assert!(pair.witnessed_same());
    assert_eq!(pair.sites[0].witnesses, 1);
    let [alias] = pair.sites[0].widened.as_slice() else { panic!("{pair:?}") };
    assert!(s.verdict.as_ref().unwrap().used.contains(alias));
    assert_eq!(s.verdict.unwrap().total, 2);
}

#[test]
fn wp515_changed_callee_and_never_instantiated_widening_name_the_use() {
    for (tag, body, reason) in [
        ("wp515-wrong", "int b=choose(1);", "supplied entity differs"),
        (
            "wp515-dependent",
            "template<class T>int f(T t){return choose(t);}",
            "definition candidates differ",
        ),
    ] {
        let s = twin(tag, body);
        assert!(s.by_outcome.is_none());
        let v = s.verdict.unwrap();
        assert_eq!(
            v.findings
                .iter()
                .filter(|f| f.name.contains("witness ")
                    && f.name.contains("a.cpp@")
                    && f.name.contains(reason))
                .count(),
            2,
            "{v:?}"
        );
    }
}

#[test]
fn wp515_unchanged_using_is_allowed_but_an_edited_one_is_not() {
    let original = "namespace misc {int stay();} namespace legacy { using ::misc::stay; }\n";
    let body = "int a=choose(1L); int c=stay();";
    let ok = with_route("wp515-existing", body, original, original);
    assert!(ok.by_outcome.is_some(), "{:?}", ok.verdict);
    // Same entity, same digest and same lookup outcome, but the
    // introducing declaration itself has been rewritten by the run.
    let changed = original.replace("::misc::stay", "misc::stay");
    let bad = with_route("wp515-edited", body, original, &changed);
    assert!(bad.by_outcome.is_none());
    let v = bad.verdict.unwrap();
    assert!(v.findings.iter().any(|f| f.name.contains("using declaration was edited")), "{v:?}");
}

#[test]
fn wp515_other_steps_between_nomination_and_entity_are_not_usings() {
    for (tag, route) in [
        ("transitive", "namespace misc {int stay();} namespace legacy {using namespace misc;}"),
        ("inline", "namespace legacy {inline namespace nested {int stay();}}"),
        ("anonymous", "namespace legacy {namespace {int stay();}}"),
        (
            "namespace-alias",
            "namespace misc {int stay();} namespace shortname=misc; namespace legacy {using shortname::stay;}",
        ),
    ] {
        let s =
            with_route(&format!("wp515-{tag}"), "int a=choose(1L); int c=stay();", route, route);
        assert!(s.by_outcome.is_none(), "{tag}: {:?}", s.by_outcome);
        let v = s.verdict.unwrap();
        assert_eq!(v.kind, VerdictKind::Mismatch, "{tag}: {v:?}");
        assert!(
            v.findings.iter().any(|f| f.name.contains("inexact pre-image route")),
            "{tag}: {v:?}"
        );
    }
}

#[test]
fn wp515_dependent_defaults_unevaluated_operands_and_discarded_arms_refuse_a_new_candidate() {
    for (tag, body) in [
        ("default", "template<class T> int f(int x=choose(T{})){return x;}"),
        ("unevaluated", "template<class T> auto f(T t)->decltype(choose(t));"),
        (
            "discarded",
            "template<class T> int f(T t){if constexpr(false) return choose(t); return 0;}",
        ),
    ] {
        let s = twin(&format!("wp515-{tag}"), body);
        assert!(s.by_outcome.is_none(), "{tag}: {:?}", s.by_outcome);
        let v = s.verdict.unwrap();
        assert_eq!(v.kind, VerdictKind::Mismatch, "{tag}: {v:?}");
        assert!(
            v.findings.iter().any(|f| f.name.contains("definition candidates differ")),
            "{tag}: {v:?}"
        );
    }
}

#[test]
fn wp516_import_records_every_consumed_shadow_but_only_mover_selection_gives_standing() {
    for (tag, body, selected) in
        [("wp516-used", "int a=choose(1L);", 1), ("wp516-unused", "int unused;", 0)]
    {
        let s = twin(tag, body);
        let imports = &s.rule_use.as_ref().unwrap().created;
        assert_eq!(imports.len(), 2, "{imports:?}");
        assert_eq!(imports[0].declaration, imports[1].declaration);
        assert_ne!(imports[0].shadow, imports[1].shadow);
        assert_eq!(imports.iter().filter(|r| r.resolved).count(), selected);
        let mut keys = vec![imports[0].declaration, imports[0].shadow, imports[1].shadow];
        keys.sort_unstable();
        assert_eq!(s.verdict.unwrap().used, keys);
    }
}

fn refused(s: Shard, reason: &str) {
    assert!(s.by_outcome.is_none(), "{:?}", s.by_outcome);
    let v = s.verdict.unwrap();
    assert_eq!(v.kind, VerdictKind::Mismatch, "{v:?}");
    assert_eq!(
        v.findings
            .iter()
            .filter(|f| f.name.contains("witness ") && f.name.contains(reason))
            .count(),
        2,
        "{v:?}"
    );
}

#[test]
fn wp515_applied_span_cannot_pair_the_directive_or_its_use_even_with_identical_bytes() {
    for (tag, text, reason) in [
        ("wp515-dirspan", "using namespace legacy;", "directive changed"),
        ("wp515-usespan", "choose", "edited use"),
    ] {
        refused(overlay_case(tag, "int a=choose(1L);", "", "", Some(text), true), reason);
    }
}

#[test]
fn wp515_unselected_candidate_through_a_second_directive_refuses() {
    let route = "namespace misc { constexpr int choose(char){return 9;} } namespace legacy { using namespace misc; }\n";
    refused(
        with_route("wp515-transunsel", "int a=choose(1L);", route, route),
        "inexact pre-image route",
    );
}

#[test]
fn wp515_using_whose_qualifier_crosses_an_inline_namespace_or_directive_refuses() {
    for (tag, route) in [
        (
            "wp515-inlineq",
            "namespace misc { inline namespace v1 { int stay(); } } namespace legacy { using misc::stay; }",
        ),
        (
            "wp515-udirq",
            "namespace misc { int stay(); } namespace hub { using namespace misc; } namespace legacy { using hub::stay; }",
        ),
    ] {
        refused(
            with_route(tag, "int a=choose(1L); int c=stay();", route, route),
            "inexact pre-image route",
        );
    }
}

#[test]
fn wp515_spanless_same_length_edit_cannot_prove_an_unchanged_using() {
    let before = "namespace misc {int stay();} namespace legacy { using ::misc::stay; }\n";
    let after = before.replace("::misc::stay", "  misc::stay");
    assert_eq!(before.len(), after.len());
    refused(
        overlay_case(
            "wp515-spanless",
            "int c=stay(); int a=choose(1L);",
            before,
            &after,
            None,
            false,
        ),
        "using declaration was edited",
    );
}

#[test]
fn wp515_an_unchanged_using_disappears_from_one_selected_route() {
    // Both introductions name misc::stay. Changing only the flag moves
    // the bridge introduction past the call, leaving the direct one.
    let body = r"
namespace misc { int stay(); }
namespace bridge { using ::misc::stay; }
namespace legacy {
#if EARLY
using ::bridge::stay;
#endif
using ::misc::stay;
}
int a=choose(1L); int c=stay();
#if !EARLY
namespace legacy { using ::bridge::stay; }
#endif";
    let early = "#define EARLY 1\n";
    let good = with_route("wp515-both-routes", body, early, early);
    assert!(good.by_outcome.is_some(), "{:?}", good.verdict);
    let bad = with_route("wp515-lost-route", body, early, "#define EARLY 0\n");
    assert!(bad.by_outcome.is_none(), "{:?}", bad.by_outcome);
    let v = bad.verdict.unwrap();
    assert_eq!(v.kind, VerdictKind::Mismatch);
    assert_eq!(v.total, 2, "{v:?}");
    assert_eq!(
        v.findings
            .iter()
            .filter(
                |f| f.name.contains("a.cpp@") && f.name.contains("using declaration disappeared")
            )
            .count(),
        2,
        "{v:?}"
    );
}
