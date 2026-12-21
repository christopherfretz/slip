//! WP-289 and WP-494. Step 2r handles the stringized argument. Kiln
//! identifies failed attempts independently of the holder's verdict.
//! Every image is a `slip rename` of `f` to `renamed`
//! (no namespace rule) over `gstr-attempt/<probe>/pre/`, as in `wp285.rs`.
//!
//! The `ASSERT_NO_ERROR` shape: a stringized argument streamed into a
//! stream class while a template `operator<<(OS &&, const T &)` is tried
//! with `T = char[N]` and fails in both images. `N` follows the
//! stringized text, so each image's attempt has its own key. A literal
//! is a string site only as the operand of an array-to-pointer decay in a
//! holder whose frame is otherwise equal; whatever reads the bound leaves
//! no string site, the holder is `changed`, and the attempts are
//! reported separately on their respective sides.

use super::wp285::{Renamed, assert_refused, assert_with_attempts, line, rename_with};
use super::{Out, path_str};

const A1: &str = "gstr-attempt/a1-bound-rekeyed";
const A2: &str = "gstr-attempt/a2-unrelated-attempt";
const W1: &str = "gstr-attempt/w1-bound-selects";
const W1U: &str = "gstr-attempt/w1u-bound-viable-unselected";
const W2: &str = "gstr-attempt/w2-second-argument";
const RENAME_A1: &str = "gstr-attempt/rename-a1";
const RENAME_W1: &str = "gstr-attempt/rename-w1";
const RENAME_W2: &str = "gstr-attempt/rename-w2";
const V_SIZEOF: &str = "gstr-attempt/v-sizeof";
const V_STD_SIZE: &str = "gstr-attempt/v-std-size";
const V_TEMPLATE_BOUND: &str = "gstr-attempt/v-template-bound";
const V_REFERENCE_TO_ARRAY: &str = "gstr-attempt/v-reference-to-array";
const V_BRACED_POINTER: &str = "gstr-attempt/v-braced-pointer";
const V_BRACED_ARRAY: &str = "gstr-attempt/v-braced-array";
const V_CONSTEXPR: &str = "gstr-attempt/v-constexpr";
const V_TEMPLATE_ARGUMENT: &str = "gstr-attempt/v-template-argument";
const V_CONDITIONAL: &str = "gstr-attempt/v-conditional";
const V_TWO_IN_ONE_EXPRESSION: &str = "gstr-attempt/v-two-in-one-expression";
const V_TWO_MACROS: &str = "gstr-attempt/v-two-macros";

pub(super) const FIXTURES: &[&str] = &[
    A1,
    A2,
    W1,
    W1U,
    W2,
    RENAME_A1,
    RENAME_W1,
    RENAME_W2,
    V_SIZEOF,
    V_STD_SIZE,
    V_TEMPLATE_BOUND,
    V_REFERENCE_TO_ARRAY,
    V_BRACED_POINTER,
    V_BRACED_ARRAY,
    V_CONSTEXPR,
    V_TEMPLATE_ARGUMENT,
    V_CONDITIONAL,
    V_TWO_IN_ONE_EXPRESSION,
    V_TWO_MACROS,
];

/// `slip rename` of the fixture with a report.
fn renamed(rel: &'static str, tag: &str) -> Renamed {
    rename_with(rel, tag, &["--report", "report.json"])
}

/// The report's `classes` table: `(class, keys)` in its order (WP-287).
fn classes(r: &Renamed) -> Vec<(String, u64)> {
    let bytes = std::fs::read(r.work.join("report.json")).expect("report.json");
    let report = slip_model::json::parse(&bytes).expect("the report");
    report.get("classes").and_then(slip_model::json::Value::as_array).map_or_else(Vec::new, |cs| {
        cs.iter()
            .map(|c| {
                let class =
                    c.get("class").and_then(slip_model::json::Value::as_str).expect("a class");
                let keys = c.get("keys").and_then(slip_model::json::Value::as_u64).expect("keys");
                (class.to_owned(), keys)
            })
            .collect()
    })
}

/// Accepted by outcome, `strings` changed string literals of `t()`, and
/// a strict difference for each one-sided substitution key.
fn assert_accepted(r: &Renamed, strings: u64, attempts: usize) {
    assert_with_attempts(r, &r.out, "t()", strings, attempts);
    assert_eq!(
        classes(r),
        [("derived_changed no_pair".to_owned(), attempts as u64)],
        "{}",
        r.shown(&r.out)
    );
}

/// Check the direct outcome and any selection or constant evaluation
/// that changed. The failed deductions remain visible on their own sides.
fn assert_kept(r: &Renamed, out: &Out, holder: &str, field: &str, unpaired: u64) {
    assert_refused(r, out, "changed", holder);
    let mut want = vec![(format!("changed {field}"), 1)];
    if unpaired > 0 {
        want.push(("derived_changed no_pair".to_owned(), unpaired));
    }
    assert_eq!(classes(r), want, "{}", r.shown(out));
    for side in ["pre", "post"] {
        super::assert_attempt(&r.work.join("report.json"), side, "Deduction");
    }
}

fn assert_rename_difference(r: &Renamed) {
    let want =
        [("changed ExprWithCleanups".to_owned(), 1), ("derived_changed no_pair".to_owned(), 1)];
    assert_eq!(classes(r), want, "{}", r.shown(&r.out));
    super::assert_attempt(&r.work.join("report.json"), "post", "Deduction");
}

// ----- the brief's images ---------------------------------------------------------------

/// a1: `ASSERT_NO_ERROR(f())` renamed. The literal `"f(): did ..."` decays
/// into `raw_ostream::operator<<(const char *)` in both images; the
/// template `operator<<(OS &&, const T &)` fails with `T = char[28]` before
/// and `char[34]` after, two one-sided attempt keys, both held by `t()`,
/// which step 2r accepts through its string site. Accepted by outcome.
#[test]
fn wp289_a1_bound_rekeyed_is_by_outcome() {
    assert_accepted(&renamed(A1, "accept"), 1, 2);
}

/// a2: a second, lost template attempt in the same holder: the rename adds
/// the template `f` to the candidates of `renamed(1)` in `t()`, where it
/// fails (`int::type`); the call still selects `m::renamed(long)`.
#[test]
fn wp289_a2_unrelated_attempt_is_by_outcome() {
    assert_accepted(&renamed(A2, "accept"), 1, 3);
}

/// w1: a template `operator<<(raw_ostream &, T (&)[N])` enabled for
/// `N == 10` only. Before, it fails (`N == 4`) and the member
/// `operator<<(StringRef)` is selected; after (`"renamed()"`, `N == 10`)
/// it is viable and selected, the literal binds to the reference and is
/// no string site. `t()` is `changed`; the selected partial differs too.
#[test]
fn wp289_w1_bound_selects_is_changed() {
    let r = renamed(W1, "wrong");
    assert_kept(&r, &r.out, "t()", "ImplicitCastExpr", 4);
}

/// w1u, review attack 2: w1 with the member `operator<<(const char *)`,
/// which wins the tie against the template (a non-template is preferred
/// when the conversions are indistinguishable). The template fails before
/// (`N == 4`) and succeeds after (`N == 10`), viable but not selected:
/// the selection is the same, and clang++-19 agrees (the template
/// `= delete` compiles in both images). The failed attempt is on the
/// pre-image only. Kiln commits no completed deduction key. The
/// string site accounts for the holder's change. Accepted by outcome.
#[test]
fn wp289_w1u_bound_viable_unselected_is_by_outcome() {
    assert_accepted(&renamed(W1U, "accept"), 1, 4);
}

/// w2: the holder has the stringized site and another call,
/// `renamed(static_cast<short>(7))`, whose selection the rename changes:
/// `::renamed(int)` (a promotion) joins and beats `m::renamed(long)`.
/// `t()` is `changed`, and the attempts are listed.
#[test]
fn wp289_w2_second_argument_is_changed() {
    let r = renamed(W2, "wrong");
    assert_kept(&r, &r.out, "t()", "StringLiteral", 2);
}

/// rename-a1: the rename of the template `f` to `renamed` adds it to the
/// candidates of `renamed(1)` (where it fails: `int::type`) and of
/// `renamed(S())` in `u()`, where it ties `m::renamed(const S &)` and
/// loses to the non-template. Both selections are the same: the failed
/// attempt on the post-image only is reported as evidence. The rename
/// verifies by outcome because the strict deduction record differs.
#[test]
fn wp289_rename_a1_added_failing_template_is_verified() {
    let r = renamed(RENAME_A1, "accept");
    let shown = r.shown(&r.out);
    assert_eq!(r.out.code(), Some(0), "{shown}");
    assert!(r.out.stdout.lines().any(|l| l == "state verified_by_outcome"), "{shown}");
    assert!(line(&r.out, "tier ").is_some_and(|l| l.starts_with("tier by_outcome: ")), "{shown}");
    assert_eq!(classes(&r), [("derived_changed no_pair".to_owned(), 1)], "{shown}");
    super::assert_attempt(&r.work.join("report.json"), "post", "Deduction");
}

/// rename-w1: rename-a1 with `renamed(D())`, `D` derived from `S`: the
/// renamed template deduces `T = D` and is an exact match, better than
/// `m::renamed(const S &)`'s derived-to-base conversion. `u()` is
/// `changed`, and the failed attempt is listed.
#[test]
fn wp289_rename_w1_selection_changed_is_changed() {
    let r = renamed(RENAME_W1, "wrong");
    assert_refused(&r, &r.out, "changed", "u()");
    assert_rename_difference(&r);
}

/// rename-w2, the refused twin of `wp285_attempt_beside_a_string_is_discharged_without_a_namespace_rule`:
/// beside the accepted string of `t()`, the renamed template fails for
/// `renamed(1)` in `u()` and is selected for `renamed(D())` (an exact
/// match against `m::renamed(const B &)`'s derived-to-base conversion).
/// `u()` is `changed`; the failed attempt is listed.
#[test]
fn wp289_rename_w2_attempt_beside_a_changed_selection_is_changed() {
    let r = renamed(RENAME_W2, "wrong");
    let shown = r.shown(&r.out);
    assert_eq!(r.out.code(), Some(1), "{shown}");
    assert!(r.out.stdout.lines().any(|l| l == "state not_verified"), "{shown}");
    assert!(r.out.stdout.lines().any(|l| l.starts_with("finding changed u(): ")), "{shown}");
    let note =
        format!("note: stringised argument changed {} t() (1)", path_str(&r.pre.join("m.cpp")));
    assert!(r.out.stdout.lines().any(|l| l == note), "{note}: {shown}");
    assert_rename_difference(&r);
}

// ----- the bug class "an accepted holder that hides a changed selection" ----------------
//
// Each variant streams `#x` (the template's attempts) and uses the
// literal once more in the same holder.

/// `g(sizeof(#x))`: no decay, no string site.
#[test]
fn wp289_variant_sizeof_is_changed() {
    let r = renamed(V_SIZEOF, "wrong");
    assert_kept(&r, &r.out, "t()", "StringLiteral", 2);
}

/// `g(size(#x))` with a `size(const T (&)[N])` deducing the bound.
#[test]
fn wp289_variant_std_size_is_changed() {
    let r = renamed(V_STD_SIZE, "wrong");
    assert_kept(&r, &r.out, "t()", "StringLiteral", 4);
}

/// `g(#x)` with a template `g(const char (&)[N])` deducing the bound.
#[test]
fn wp289_variant_template_bound_is_changed() {
    let r = renamed(V_TEMPLATE_BOUND, "wrong");
    assert_kept(&r, &r.out, "t()", "StringLiteral", 2);
}

/// `auto &r = #x`: a reference to the array.
#[test]
fn wp289_variant_reference_to_array_is_changed() {
    let r = renamed(V_REFERENCE_TO_ARRAY, "wrong");
    assert_kept(&r, &r.out, "t()", "StringLiteral", 2);
}

/// `const char a[]{#x}`: the literal initialises an array of its bound.
#[test]
fn wp289_variant_braced_array_is_changed() {
    let r = renamed(V_BRACED_ARRAY, "wrong");
    assert_kept(&r, &r.out, "t()", "StringLiteral", 2);
}

/// `const char *p{#x}`: a braced initialiser that decays the literal; the
/// pointer's value is the literal's, nothing reads the bound. Accepted by
/// outcome.
#[test]
fn wp289_variant_braced_pointer_is_by_outcome() {
    assert_accepted(&renamed(V_BRACED_POINTER, "accept"), 2, 2);
}

/// `constexpr char c = #x[0]; X<c>::v()`: a constant read from the
/// literal is a template argument.
#[test]
fn wp289_variant_constexpr_is_changed() {
    let r = renamed(V_CONSTEXPR, "wrong");
    assert_kept(&r, &r.out, "t()", "StringLiteral", 2);
}

/// `tag<#x>()`: the literal is a template argument (a class type deduced
/// from `const char (&)[N]`).
#[test]
fn wp289_variant_template_argument_is_changed() {
    let r = renamed(V_TEMPLATE_ARGUMENT, "wrong");
    assert_kept(&r, &r.out, "t()", "StringLiteral", 2);
}

/// `sizeof(true ? #x : "abc")`: two literals in one expression; before,
/// both are `char[4]` and the result is an array, after they differ and
/// decay.
#[test]
fn wp289_variant_conditional_is_changed() {
    let r = renamed(V_CONDITIONAL, "wrong");
    assert_kept(&r, &r.out, "t()", "StringLiteral", 2);
}

/// `Message << #x << #x; g(#x, #x)`: two literals in one expression, each
/// decayed. Accepted by outcome, four strings.
#[test]
fn wp289_variant_two_in_one_expression_is_by_outcome() {
    assert_accepted(&renamed(V_TWO_IN_ONE_EXPRESSION, "accept"), 4, 2);
}

/// `two(#x, #y)`, two macro arguments that share a bound before
/// (`char[4]`): `template <class T> two(const T &, const T &)` deduces
/// before and fails after, the non-template `two(const char *, const char
/// *)` selected in both (it wins the tie before). The failed deduction is
/// absent from the attempt list. The operator attempts are evidence.
/// Accepted by outcome.
#[test]
fn wp289_variant_two_macros_is_by_outcome() {
    assert_accepted(&renamed(V_TWO_MACROS, "accept"), 2, 2);
}
