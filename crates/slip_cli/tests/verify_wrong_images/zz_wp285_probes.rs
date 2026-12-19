//! Review probes for WP-285: G-str without a namespace rule where the
//! stringized literal's bytes or bound are read at compile time. Each is a
//! `slip rename --from f --to renamed` (no namespace rule) over
//! `tests/zz-gstr-probes/<probe>/pre/`. A post-image that clang rejects, or
//! whose types differ, must not be accepted.

use super::{Out, case_scratch::Scratch, common, parse_fixture, path_str, slip};

fn rename(probe: &str) -> Out {
    let rel = format!("../zz-gstr-probes/{probe}");
    let work = Scratch::from_root(common::work_root, &format!("zz-wp285-{probe}")).unwrap();
    let (pre, plan) = parse_fixture(&rel, &work);
    let out = slip(
        &work,
        &[
            "rename", "--plan", &plan, "--from", "f", "--to", "renamed", "--owned",
            path_str(&pre), "--store", "store", "-j", "1",
        ],
    );
    eprintln!("=== {probe}: {:?}\n{}\n{}", out.code(), out.stdout, out.stderr);
    out
}

fn accepted(out: &Out) -> bool {
    out.stdout.lines().any(|l| l == "state verified_by_outcome" || l == "state verified")
}

#[test]
fn zz_wp285_static_assert_reads_the_string_is_not_accepted() {
    let out = rename("static-assert");
    assert!(!accepted(&out), "clang rejects the post-image: static_assert reads #e[0]");
}

#[test]
fn zz_wp285_char_array_bound_is_not_accepted() {
    let out = rename("char-array");
    assert!(!accepted(&out), "the array's bound is the literal's");
}

#[test]
fn zz_wp285_template_char_is_not_accepted() {
    let out = rename("template-char");
    assert!(!accepted(&out), "tag<'f'> vs tag<'r'>: another specialisation");
}

#[test]
fn zz_wp285_strlen_bound_is_not_accepted() {
    let out = rename("strlen-bound");
    assert!(!accepted(&out), "char[8] vs char[14]: a type changes");
}

#[test]
fn zz_wp285_decltype_sizeof_is_not_accepted() {
    let out = rename("decltype-sizeof");
    assert!(!accepted(&out), "sizeof(decltype(#e)) reads the bound");
}

#[test]
fn zz_wp285_if_constexpr_observed() {
    let out = rename("if-constexpr");
    // Policy probe: a compile-time read of the bytes that selects a branch.
    // Accepted by outcome is the C3 policy; strict would be wrong.
    assert!(!out.stdout.lines().any(|l| l.starts_with("tier strict")), "never strict");
}

#[test]
fn zz_wp285_va_args_observed() {
    let out = rename("va-args");
    assert!(!out.stdout.lines().any(|l| l.starts_with("tier strict")), "never strict");
}
