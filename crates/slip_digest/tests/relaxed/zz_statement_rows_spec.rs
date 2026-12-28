//! Review probe: two specializations of one loop exchange the operators that
//! they select. Only the specialization in each row tells the two apart.

use super::*;

#[test]
fn zz_statement_rows_name_their_specialization() {
    let src = |first: &str, second: &str| {
        format!(
            "namespace acme {{
struct E {{}}; struct F {{}};
bool operator!=(E, E); bool operator!=(F, F);
struct I1 : {first} {{ int operator*(); I1 &operator++(); }};
struct I2 : {second} {{ int operator*(); I2 &operator++(); }};
struct R1 {{ I1 begin(); I1 end(); }};
struct R2 {{ I2 begin(); I2 end(); }};
template <class C> void loop(C &c) {{ for (auto x : c) (void)x; }}
}}
void g(acme::R1 &a, acme::R2 &b) {{ acme::loop(a); acme::loop(b); }}"
        )
    };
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
    let unit_of = |text: &str| {
        with_snippet_parsed(text, true, |input, _| {
            let opts = Options { rule_use: true, ..default_opts(&rules, Detail::All) };
            let out = digest_relaxed(input, &opts, &[], Relax::production(full_tables()));
            let [unit] = &out.relaxed[..] else { panic!("one unit has a site") };
            let [site] = &unit.sites[..] else { panic!("{:?}", unit.sites) };
            assert_eq!(site.kind, SiteKind::Statement);
            (unit.key, unit.digest, unit.frame, site.payload, unit.relaxed)
        })
    };
    let (a, b) = (unit_of(&src("E", "F")), unit_of(&src("F", "E")));
    assert_eq!((a.0, a.1, a.2, a.3), (b.0, b.1, b.2, b.3), "the pattern is the same");
    assert_ne!(a.4, b.4, "the selections were exchanged");
}
