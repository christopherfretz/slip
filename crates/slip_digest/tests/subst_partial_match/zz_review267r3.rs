//! Re-check 3 of WP-267: WA-hunt probes (not permanent; `zz_`).
use super::*;

fn ns(n: &str) -> Digest {
    ns_key(n)
}

fn rules_wrong() -> RuleTable {
    RuleTable::new(vec![Rule {
        parent: Parent::Unit(ns("n2")),
        kind: KeyKind::Class,
        name: ident("A"),
        disc: None,
        to_parent: Parent::Unit(ns("n1")),
        to_name: ident("A"),
    }])
    .expect("rules")
}

fn rules_ctl() -> RuleTable {
    RuleTable::new(vec![Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: ident("m1"),
        disc: None,
        to_parent: Parent::Root,
        to_name: ident("n1"),
    }])
    .expect("rules")
}

macro_rules! zz {
    ($test:ident, $std:literal) => {
        #[test]
        fn $test() {
            let d = concat!("zz_r3/", stringify!($test));
            let pre_src = include_str!(concat!("zz_r3/", stringify!($test), "_pre.cpp"));
            let post_src = include_str!(concat!("zz_r3/", stringify!($test), "_post.cpp"));
            let ctl_src = include_str!(concat!("zz_r3/", stringify!($test), "_ctl.cpp"));
            probe(d, [pre_src, post_src, ctl_src], $std);
        }
    };
}

fn probe(name: &str, [a, b, c]: [&str; 3], std: &str) {
    let extra = Extra::default();
    let pre = inspect_std(a, std, &RuleTable::empty(), &extra, |_| ());
    let post = inspect_std(b, std, &rules_wrong(), &extra, |_| ());
    let ctl = inspect_std(c, std, &rules_ctl(), &extra, |_| ());
    let wrong = compare(&pre.0, &post.0);
    let control = compare(&pre.0, &ctl.0);
    let subst: Vec<_> = causes(&pre.0)
        .into_iter()
        .filter(|(n, _)| n.starts_with(UNIT_NAME) || n.starts_with("<substitution"))
        .collect();
    eprintln!(
        "ZZ {name}: keys={:?} partial={} rows={} unaccounted={:?} differing={:?} wrong={:?} control={:?} pre_causes={subst:?}",
        pre.1.keys,
        pre.1.partial_keys,
        pre.1.keyed_rows,
        pre.1.unaccounted,
        differing(&pre.1, &post.1),
        wrong,
        control.kind,
    );
    assert_ne!(wrong.kind, VerdictKind::Verified, "{name}: WRONG IMAGE VERIFIES {wrong:?}");
}

zz!(zz_op_plus_alias, "c++17");
zz!(zz_op_plus_direct, "c++17");
zz!(zz_op_comma_alias, "c++17");
zz!(zz_op_comma_direct, "c++17");
zz!(zz_op_neg_alias, "c++17");
zz!(zz_op_neg_direct, "c++17");
zz!(zz_op_compl_alias, "c++17");
zz!(zz_op_compl_direct, "c++17");
zz!(zz_var_partial_alias, "c++17");
zz!(zz_var_partial_direct, "c++17");
zz!(zz_alias_in_nested_id, "c++17");
zz!(zz_alias_as_match_arg, "c++17");
zz!(zz_default_op_in_match, "c++17");
zz!(zz_constrained_partial_sizeof, "c++20");
zz!(zz_alias_of_alias_op, "c++17");
zz!(zz_alias_nttp_sizeof, "c++17");
zz!(zz_class_member_type_in_match, "c++17");
zz!(zz_class_static_in_match, "c++17");
zz!(zz_fn_sig_in_match, "c++17");
zz!(zz_var_template_in_match, "c++17");
zz!(zz_fn_body_auto_in_match, "c++17");
zz!(zz_rewritten_ne_direct, "c++20");
zz!(zz_rewritten_ne_alias, "c++20");
zz!(zz_reversed_eq_direct, "c++20");

/// Kiln WP-4476's shape (a member template's default argument of a class
/// template, delegated from a match): is the account / a sentinel honest?
#[test]
fn zz_wp4476_member_default() {
    use super::review_cases::{proof_image, proof_rename_rule};
    let src = include_str!("zz_r3/zz_wp4476_member_default.cpp");
    let pre = proof_image(src, "PRE_IMAGE", &RuleTable::empty());
    let wrong = proof_image(src, "B", &proof_rename_rule());
    let ctl = proof_image(src, "n=m", &relocate_rule());
    let w = compare(&pre.0, &wrong.0);
    let c = compare(&pre.0, &ctl.0);
    eprintln!(
        "ZZ wp4476: keys={:?} rows={} unaccounted={:?} wrong={w:?} control={:?} causes={:?}",
        pre.1.keys,
        pre.1.keyed_rows,
        pre.1.unaccounted,
        c.kind,
        causes(&pre.0)
            .into_iter()
            .filter(|(n, _)| n.starts_with(UNIT_NAME) || n.starts_with("<substitution"))
            .collect::<Vec<_>>()
    );
    assert_ne!(w.kind, VerdictKind::Verified, "WRONG IMAGE VERIFIES {w:?}");
}
