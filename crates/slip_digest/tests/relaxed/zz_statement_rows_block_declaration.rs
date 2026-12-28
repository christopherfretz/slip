//! Review probe: a block-scope operator declaration makes a rebuilt range-for
//! keep another list than its pattern. Its list stays strict.

use super::*;

#[test]
fn zz_a_rebuilt_list_that_is_not_the_patterns_stays_strict() {
    let src = "namespace acme {
struct It { int operator*() const; It &operator++(); };
struct R { It begin() const; It end() const; };
bool operator!=(It, It);
template <class T> void f(T c) {
  bool operator!=(It, It);
  auto g = [](const auto &d) { for (auto x : d) (void)x; };
  g(c);
}
}
void g() { acme::f(acme::R()); }";
    let name = |text: &str| Name::Identifier(text.as_bytes().to_vec());
    let rule = Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: name("acme"),
        disc: None,
        to_parent: Parent::Root,
        to_name: name("legacy"),
    };
    let rules = RuleTable::new(vec![rule]).unwrap();
    with_snippet_parsed(src, true, |input, _| {
        let opts = Options { rule_use: true, ..default_opts(&rules, Detail::All) };
        let out = digest_relaxed(input, &opts, &[], Relax::production(full_tables()));
        assert_eq!(counter_val(&out, "digest.relax.sites.stmt_not_admitted.list"), 1);
    });
}
