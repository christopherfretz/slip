//! Declared forwarders through the production Verify worker.

use slip_model::declared::Forwarder;
use slip_model::keys::Key;

use super::{
    Declared, Digest, KeyKind, Name, Parent, Rule, Shard, Tree, VerdictKind, kind, rename_ns, write,
};

fn direct(shard: &Shard) -> u64 {
    shard.rule_use.as_ref().unwrap().uses.iter().map(|rule| rule.direct).sum()
}

fn namespace(names: &[&str]) -> Digest {
    let mut parent = Parent::Root;
    for name in names {
        parent = Parent::Unit(
            Key {
                kind: KeyKind::Namespace,
                parent,
                name: Name::Identifier(name.as_bytes().to_vec()),
                disc: None,
            }
            .id(),
        );
    }
    let Parent::Unit(key) = parent else { panic!("nonempty namespace") };
    key
}

fn forwarder(scope: &[&str], qualifier: &[&str]) -> Forwarder {
    Forwarder {
        scope: namespace(scope),
        qualifier: namespace(qualifier),
        name: Name::Identifier(b"pick".to_vec()),
    }
}

fn prepare(pre: &str, post: &str) -> Tree {
    let tree = Tree::new("d2a-forwarder", &[("a.cpp", pre)]);
    write(&tree.post.join("a.cpp"), post);
    let observer = tree.observer();
    let map = tree.map(&observer);
    assert_eq!(map.outcome.status, slip_model::Status::Ok, "{:?}", map.outcome);
    tree
}

fn compare_tree(tree: &Tree, rule: Rule, forwarders: Vec<Forwarder>) -> Shard {
    let declared = Declared::new(vec![rule], vec![], vec![], vec![])
        .unwrap()
        .with_files(Some(tree.files(&[])))
        .with_forwarders(forwarders)
        .unwrap();
    let shard = tree.verify_with(&tree.observer(), &tree.params(declared)).unwrap();
    assert_eq!(shard.outcome.status, slip_model::Status::Ok, "{:?}", shard.outcome);
    shard
}

fn compare(pre: &str, post: &str, forwarders: Vec<Forwarder>) -> Shard {
    compare_tree(&prepare(pre, post), rename_ns("acme", "legacy"), forwarders)
}

fn assert_observed_and_used(shard: &Shard, declaration: &Forwarder) {
    let id = declaration.id();
    let observed_prefix = format!("verify.forwarders.observed.{id}.");
    let use_prefix = format!("verify.forwarders.use.{id}.");
    let receipt = |prefix: &str| {
        shard.counters.iter().filter(|c| c.value == 1).find_map(|c| c.name.strip_prefix(prefix))
    };
    let observation = receipt(&observed_prefix).expect("observed declaration receipt");
    let targets: Vec<_> = observation.split('.').skip(2).collect();
    let route = receipt(&use_prefix).expect("route receipt");
    let entity = route.split('.').nth(5).expect("route's normalized target");
    assert!(targets.contains(&entity), "{route} did not target a recorded shadow in {observation}");
}

const PRE: &str = "
namespace legacy::detail {
int pick(int) { return 1; }
template<class T> int holder(T t) { return pick(t); }
}
";

#[test]
fn unrelated_forwarder_declarations_leave_verify_inert() {
    let post = PRE.replace("legacy::", "acme::");
    let tree = prepare(PRE, &post);
    let rule = rename_ns("acme", "legacy");
    let declaration = forwarder(&["legacy", "detail"], &["acme", "detail"]);
    let strict = compare_tree(&tree, rule.clone(), vec![]);
    let mut checked = compare_tree(&tree, rule, vec![declaration]);
    assert_eq!(kind(&checked), VerdictKind::Verified);
    checked.binding.clone_from(&strict.binding);
    assert_eq!(checked, strict);
}

#[test]
fn declared_forwarder_preserves_existing_outcome_tier_for_equal_indeterminate_units() {
    // Reuse the WP-342 control with two equal indeterminate substitutions.
    let substitutions = include_str!("../wrong-images/wp342/c1-control/pre/a.cpp");
    let pre = format!("{substitutions}\n{PRE}");
    let post = format!(
        "{substitutions}\n\
         namespace mason::detail {{ int pick(int) {{ return 1; }} }}\n\
         namespace legacy::detail {{\n\
         using ::mason::detail::pick;\n\
         template<class T> int holder(T t) {{ return pick(t); }}\n\
         }}\n"
    );
    let declaration = forwarder(&["legacy", "detail"], &["mason", "detail"]);
    let checked = compare_tree(
        &prepare(&pre, &post),
        rename_ns("mason", "legacy"),
        vec![declaration.clone()],
    );
    assert_observed_and_used(&checked, &declaration);
    assert_eq!(kind(&checked), VerdictKind::Mismatch);
    let tier = checked.by_outcome.expect("the two substitutions are still waivable");
    assert_eq!(tier.keys, 2);
}

#[test]
fn declared_old_root_forwarder_preserves_a_dependent_found_set() {
    let post = "
namespace acme::detail { int pick(int) { return 1; } }
namespace legacy::detail {
using ::acme::detail::pick;
template<class T> int holder(T t) { return pick(t); }
}
";
    let tree = prepare(PRE, post);
    let rule = rename_ns("acme", "legacy");
    let declaration = forwarder(&["legacy", "detail"], &["acme", "detail"]);
    let checked = compare_tree(&tree, rule.clone(), vec![declaration.clone()]);
    assert_eq!(kind(&checked), VerdictKind::Verified, "{:?}", checked.verdict);
    assert_observed_and_used(&checked, &declaration);
    let strict = compare_tree(&tree, rule, vec![]);
    assert_eq!(kind(&strict), VerdictKind::Mismatch, "{:?}", strict.verdict);
    assert_eq!(checked.digests, strict.digests, "the published digests stay strict");
    assert_eq!(direct(&strict), direct(&checked) + 2, "only the two added rows leave the census");
}

#[test]
fn declared_new_root_forwarder_preserves_a_dependent_found_set() {
    let post = "
namespace legacy::detail { int pick(int) { return 1; } }
namespace acme::detail {
using ::legacy::detail::pick;
template<class T> int holder(T t) { return pick(t); }
}
";
    let declaration = forwarder(&["acme", "detail"], &["legacy", "detail"]);
    let tree = prepare(PRE, post);
    let rule = rename_ns("acme", "legacy");
    let checked = compare_tree(&tree, rule.clone(), vec![declaration.clone()]);
    assert_eq!(kind(&checked), VerdictKind::Verified, "{:?}", checked.verdict);
    assert_observed_and_used(&checked, &declaration);
    let strict = compare_tree(&tree, rule, vec![]);
    assert_eq!(checked.ownership, strict.ownership, "ownership lists count original entities");
}

#[test]
fn declared_forwarder_accepts_an_exact_nested_relocation_rule() {
    let pre = "namespace outer::legacy { int pick(int) { return 1; } }";
    let post = "
namespace outer::acme { int pick(int) { return 1; } }
namespace outer::legacy { using ::outer::acme::pick; }
";
    let mut rule = rename_ns("acme", "legacy");
    rule.parent = Parent::Unit(namespace(&["outer"]));
    rule.to_parent = rule.parent;
    let declaration = forwarder(&["outer", "legacy"], &["outer", "acme"]);
    let checked = compare_tree(&prepare(pre, post), rule, vec![declaration]);
    assert_eq!(kind(&checked), VerdictKind::Verified, "{:?}", checked.verdict);
}

#[test]
fn declared_forwarder_accepts_a_typed_function_template_shadow() {
    let pre = "
namespace legacy::detail {
template<class T> int pick(T) { return 1; }
template<class T> int holder(T t) { return pick(t); }
}
";
    let post = "
namespace acme::detail { template<class T> int pick(T) { return 1; } }
namespace legacy::detail {
using ::acme::detail::pick;
template<class T> int holder(T t) { return pick(t); }
}
";
    let declaration = forwarder(&["legacy", "detail"], &["acme", "detail"]);
    let checked = compare(pre, post, vec![declaration.clone()]);
    assert_eq!(kind(&checked), VerdictKind::Verified, "{:?}", checked.verdict);
    assert_observed_and_used(&checked, &declaration);
}

const CHAIN_PRE: &str = "
namespace legacy::detail {
int pick(int) { return 1; }
int pick(long) { return 2; }
template<class T> int holder(T t) { return pick(t); }
}
int main() { return legacy::detail::holder(1) + legacy::detail::holder(1L); }
";

const CHAIN_POST: &str = "
namespace legacy::detail { int pick(int) { return 1; } }
namespace acme::detail {
int pick(long) { return 2; }
using ::legacy::detail::pick;
}
namespace legacy::detail {
using ::acme::detail::pick;
template<class T> int holder(T t) { return pick(t); }
}
int main() { return legacy::detail::holder(1) + legacy::detail::holder(1L); }
";

#[test]
fn declared_forwarder_chain_can_return_its_own_namespace_overload() {
    let old = forwarder(&["legacy", "detail"], &["acme", "detail"]);
    let new = forwarder(&["acme", "detail"], &["legacy", "detail"]);
    let checked = compare(CHAIN_PRE, CHAIN_POST, vec![old.clone(), new.clone()]);
    assert_eq!(kind(&checked), VerdictKind::Verified, "{:?}", checked.verdict);
    let observed = format!("verify.forwarders.observed.{}.", old.id());
    let old_targets = checked
        .counters
        .iter()
        .find_map(|c| c.name.strip_prefix(&observed))
        .expect("old side has an exact observation");
    assert_eq!(old_targets.split('.').skip(2).count(), 2, "both actual shadow targets");
    assert!(
        checked.counters.iter().any(|c| {
            let Some(chain) = c.name.strip_prefix("verify.forwarders.chain.") else { return false };
            let steps = chain.split('.').skip(1).step_by(3).collect::<Vec<_>>();
            steps == [old.id().to_string(), new.id().to_string()]
        }),
        "old forwarder must record its chain through the new forwarder"
    );
}

#[test]
fn declared_forwarder_chain_rejects_an_undeclared_new_step() {
    refuses(
        CHAIN_PRE,
        CHAIN_POST,
        forwarder(&["legacy", "detail"], &["acme", "detail"]),
        "existing using-declaration or shadow has no identical pre-image unit",
    );
}

const EXISTING_USING_PRE: &str = "
namespace source { int pick(int n) { return n + 1; } }
namespace other { int pick(int n) { return n + 2; } }
namespace legacy::detail {
using ::source::pick;
template<class T> int holder(T t) { return pick(t); }
}
int main() { return legacy::detail::holder(1); }
";

const EXISTING_USING_POST: &str = "
namespace source { int pick(int n) { return n + 1; } }
namespace other { int pick(int n) { return n + 2; } }
namespace acme::detail { using ::source::pick; }
namespace legacy::detail {
using ::acme::detail::pick;
template<class T> int holder(T t) { return pick(t); }
}
int main() { return legacy::detail::holder(1); }
";

#[test]
fn declared_forwarder_chain_accepts_an_unchanged_existing_using() {
    let old = forwarder(&["legacy", "detail"], &["acme", "detail"]);
    let checked = compare(EXISTING_USING_PRE, EXISTING_USING_POST, vec![old.clone()]);
    assert_eq!(kind(&checked), VerdictKind::Verified, "{:?}", checked.verdict);
    let observed = format!("verify.forwarders.observed.{}.", old.id());
    assert!(checked.counters.iter().any(|c| c.name.starts_with(&observed)));
}

#[test]
fn declared_forwarder_chain_rejects_a_changed_existing_using_target() {
    let post = EXISTING_USING_POST.replace("using ::source::pick;", "using ::other::pick;");
    refuses(
        EXISTING_USING_PRE,
        &post,
        forwarder(&["legacy", "detail"], &["acme", "detail"]),
        "existing using-declaration or shadow has no identical pre-image unit",
    );
}

#[test]
fn declared_forwarder_chain_cannot_exempt_a_preexisting_declared_step() {
    let pre = format!("{CHAIN_PRE}\nnamespace acme::detail {{ using ::legacy::detail::pick; }}");
    let old = forwarder(&["legacy", "detail"], &["acme", "detail"]);
    let new = forwarder(&["acme", "detail"], &["legacy", "detail"]);
    let checked = compare(&pre, CHAIN_POST, vec![old.clone(), new.clone()]);
    assert_eq!(kind(&checked), VerdictKind::Mismatch);
    for forwarder in [old, new] {
        let id = forwarder.id();
        assert!(
            checked.counters.iter().any(|c| {
                c.name.starts_with(&format!("verify.forwarders.refutation.{id}."))
                    && c.name.ends_with(".outside_mirror")
            }),
            "the receipt must refute every chain that relies on a pre-image declaration"
        );
        assert!(
            !checked
                .counters
                .iter()
                .any(|c| { c.name.starts_with(&format!("verify.forwarders.observed.{id}.")) })
        );
    }
}

#[test]
fn declared_forwarder_survives_an_unlisted_macro_route() {
    let pre = "
#define PICK(x) pick(x)
namespace legacy::detail {
int pick(int) { return 1; }
template<class T> int holder(T t) { return PICK(t); }
}
int main() { return legacy::detail::holder(1); }
";
    let post = "
#define PICK(x) pick(x)
namespace acme::detail { int pick(int) { return 1; } }
namespace legacy::detail {
using ::acme::detail::pick;
template<class T> int holder(T t) { return PICK(t); }
}
int main() { return legacy::detail::holder(1); }
";
    let declaration = forwarder(&["legacy", "detail"], &["acme", "detail"]);
    let checked = compare(pre, post, vec![declaration.clone()]);
    assert_eq!(kind(&checked), VerdictKind::Verified, "{:?}", checked.verdict);
    let prefix = format!("verify.forwarders.site.{}.", declaration.id());
    assert!(
        checked
            .counters
            .iter()
            .any(|c| { c.name.starts_with(&prefix) && c.name.ends_with(".unlisted") }),
        "{:?}",
        checked.counters
    );
}

#[test]
fn declared_operator_forwarder_preserves_the_definition_time_operator_targets() {
    let pre = "
namespace arg { struct Value {}; }
namespace legacy::detail {
int operator+(arg::Value, arg::Value) { return 1; }
template<class T> int holder(T t) { return t + t; }
}
int main() { return legacy::detail::holder(arg::Value{}); }
";
    let post = "
namespace arg { struct Value {}; }
namespace acme::detail { int operator+(arg::Value, arg::Value) { return 1; } }
namespace legacy::detail {
using ::acme::detail::operator+;
template<class T> int holder(T t) { return t + t; }
}
int main() { return legacy::detail::holder(arg::Value{}); }
";
    let declaration = Forwarder {
        // The digest kind table assigns the plus operator tag 5.
        name: Name::Operator(5),
        ..forwarder(&["legacy", "detail"], &["acme", "detail"])
    };
    let checked = compare(pre, post, vec![declaration.clone()]);
    assert_eq!(kind(&checked), VerdictKind::Verified, "{:?}", checked.verdict);
    assert_observed_and_used(&checked, &declaration);
}

#[test]
fn declared_forwarder_preserves_a_late_overload_found_by_adl() {
    let pre = "
namespace legacy::detail {
enum Arg { Value };
int pick(int) { return 1; }
template<class T> int holder(T t) { return pick(t); }
int pick(Arg) { return 2; }
}
int main() { return legacy::detail::holder(legacy::detail::Value); }
";
    let post = "
namespace acme::detail {
enum Arg { Value };
int pick(int) { return 1; }
}
namespace legacy::detail {
using ::acme::detail::pick;
template<class T> int holder(T t) { return pick(t); }
}
namespace acme::detail { int pick(Arg) { return 2; } }
int main() { return legacy::detail::holder(acme::detail::Value); }
";
    let declaration = forwarder(&["legacy", "detail"], &["acme", "detail"]);
    let checked = compare(pre, post, vec![declaration.clone()]);
    assert_eq!(kind(&checked), VerdictKind::Verified, "{:?}", checked.verdict);
    assert_observed_and_used(&checked, &declaration);
}

#[test]
fn declaring_one_forwarder_does_not_exempt_another_using_declaration() {
    let pre = "
namespace legacy::detail { int pick(int); int other(long); }
";
    let post = "
namespace acme::detail { int pick(int); int other(long); }
namespace legacy::detail { using ::acme::detail::pick; using ::acme::detail::other; }
";
    let declaration = forwarder(&["legacy", "detail"], &["acme", "detail"]);
    let checked = compare(pre, post, vec![declaration]);
    let verdict = checked.verdict.unwrap();
    assert_eq!(verdict.kind, VerdictKind::Mismatch, "{verdict:?}");
    assert!(
        verdict
            .findings
            .iter()
            .any(|f| { f.kind == super::FindingKind::Added && f.name.contains("using") }),
        "undeclared using-declaration absent from findings: {verdict:?}"
    );
}

fn refuses(pre: &str, post: &str, forwarder: Forwarder, reason: &str) {
    let id = forwarder.id();
    let shard = compare(pre, post, vec![forwarder]);
    let verdict = shard.verdict.unwrap();
    assert_eq!(verdict.kind, VerdictKind::Mismatch, "{verdict:?}");
    assert!(verdict.findings.iter().any(|f| f.name.contains(reason)), "{verdict:?}");
    assert!(
        shard
            .counters
            .iter()
            .any(|c| { c.name == format!("verify.forwarders.refused.{id}") && c.value == 1 })
    );
}

#[test]
fn declared_forwarder_in_the_wrong_scope_cannot_hide_an_overload() {
    let post = "
namespace acme::detail { int pick(int) { return 1; } }
namespace legacy::wrong {
using ::acme::detail::pick;
template<class T> int holder(T t) { return pick(t); }
}
";
    refuses(
        PRE,
        post,
        forwarder(&["legacy", "wrong"], &["acme", "detail"]),
        "namespaces are not counterparts",
    );
}

#[test]
fn declared_forwarder_cannot_bring_a_destination_resident() {
    let pre = "
namespace acme::detail { int pick(long) { return 2; } }
namespace legacy::detail { int pick(int) { return 1; } }
";
    let post = "
namespace acme::detail {
int pick(long) { return 2; }
int pick(int) { return 1; }
}
namespace legacy::detail { using ::acme::detail::pick; }
";
    refuses(
        pre,
        post,
        forwarder(&["legacy", "detail"], &["acme", "detail"]),
        "shadow targets a destination resident",
    );
}

#[test]
fn declared_forwarder_cannot_bring_a_new_function_or_an_object() {
    let declaration = forwarder(&["legacy", "detail"], &["acme", "detail"]);
    let pre = "namespace legacy::detail { int pick(int); }";
    let post = "
namespace acme::detail { int pick(int); int pick(long); }
namespace legacy::detail { using ::acme::detail::pick; }
";
    refuses(
        pre,
        post,
        declaration.clone(),
        "shadow target has no unique determinate pre-image unit",
    );
    let pre = "namespace legacy::detail { int pick; }";
    let post = "
namespace acme::detail { int pick; }
namespace legacy::detail { using ::acme::detail::pick; }
";
    refuses(pre, post, declaration, "shadow target is not a direct namespace-scope function");
}

#[test]
fn declared_forwarder_cannot_hide_a_preexisting_using_declaration() {
    let source = "
namespace acme::detail { int pick(int); }
namespace legacy::detail { using ::acme::detail::pick; }
";
    refuses(
        source,
        source,
        forwarder(&["legacy", "detail"], &["acme", "detail"]),
        "using-declaration or shadow is present in the pre-image",
    );
}

#[test]
fn declared_forwarder_cannot_waive_a_changed_selected_overload() {
    let pre = "
namespace legacy::detail {
int pick(int) { return 1; }
int pick(long) { return 2; }
template<class T> int holder(T t) { return pick(t); }
int direct() { return pick(1L); }
}
int main() { return legacy::detail::holder(1L) + legacy::detail::direct(); }
";
    let post = "
namespace acme::detail { int pick(int) { return 1; } }
namespace legacy::detail {
using ::acme::detail::pick;
template<class T> int holder(T t) { return pick(t); }
int direct() { return pick(1L); }
}
namespace acme::detail { int pick(long) { return 2; } }
int main() { return legacy::detail::holder(1L) + legacy::detail::direct(); }
";
    let declaration = forwarder(&["legacy", "detail"], &["acme", "detail"]);
    let tree = prepare(pre, post);
    let rule = rename_ns("acme", "legacy");
    let checked = compare_tree(&tree, rule.clone(), vec![declaration.clone()]);
    assert_observed_and_used(&checked, &declaration);
    let strict = compare_tree(&tree, rule, vec![]);
    assert_eq!(direct(&strict), direct(&checked) + 2, "the checked additions leave the census");
    assert!(checked.by_outcome.is_none(), "a changed callee must not be waived");
    let verdict = checked.verdict.unwrap();
    assert_eq!(verdict.kind, VerdictKind::Mismatch, "{verdict:?}");
    for name in ["holder", "direct"] {
        assert!(
            verdict.findings.iter().any(|f| f.name.contains(name)),
            "changed {name} selection absent from findings: {verdict:?}"
        );
    }
}

#[test]
fn declared_forwarder_keeps_all_definition_time_targets_even_when_the_selected_call_agrees() {
    let pre = "
namespace legacy::detail {
int pick(int) { return 1; }
int pick(long) { return 2; }
template<class T> int holder(T t) { return pick(t); }
}
int main() { return legacy::detail::holder(1); }
";
    let post = "
namespace acme::detail { int pick(int) { return 1; } }
namespace legacy::detail {
using ::acme::detail::pick;
template<class T> int holder(T t) { return pick(t); }
}
namespace acme::detail { int pick(long) { return 2; } }
int main() { return legacy::detail::holder(1); }
";
    let declaration = forwarder(&["legacy", "detail"], &["acme", "detail"]);
    let checked = compare(pre, post, vec![declaration.clone()]);
    assert_observed_and_used(&checked, &declaration);
    let verdict = checked.verdict.unwrap();
    assert_eq!(verdict.kind, VerdictKind::Mismatch, "{verdict:?}");
    assert!(
        verdict
            .findings
            .iter()
            .any(|f| { f.kind == super::FindingKind::Changed && f.name.contains("holder") }),
        "the definition-time overload disappeared from holder's digest: {verdict:?}"
    );
}
