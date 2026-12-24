//! Pins for transform-script call edits (`replace_arg`, `swap_args`,
//! `wrap_call`, `unwrap`) on expressions whose front-end written range is
//! currently short (known limits owned by the front end's expression-range
//! unit), plus controls and the accidental-swap pin.
//!
//! Each shape is pinned as it ends today: either the argument extent guard
//! marks it `not_editable` (no edit emitted), or the short range emits an edit
//! that leaves a stray delimiter and `slip check` refuses as `not_parsed`. No
//! shape produces a silently accepted image with dropped or doubled tokens.

use super::{Out, SetState, Tree};
use std::path::PathBuf;

const PREAMBLE: &str = "\
template<int N> struct Id {};
template<class T> struct B {};
struct G { int v; };
struct C {
  int v = 1;
  int n = 2;
  C() = default;
  C(int x) : v(x), n(x + 1) {}
  C(const C&) = default;
  int m() const { return v + 3; }
  int g(C a) const { return v + a.v; }
};
int f1(C a) { return a.v + 1; }
int f1n(int x) { return x + 1; }
int f1g(G g) { return g.v + 1; }
int f1b(B<Id<21>>) { return 1; }
int f1p(B<Id<21>>* p) { delete p; return 1; }
int f2(int a, C b) { return a * 100 + b.v; }
int f2c(C a, int b) { return a.v * 100 + b; }
int f2n(int a, int b) { return a * 100 + b; }
int f2p(int a, B<Id<21>>* p) { delete p; return a; }
int f2p2(B<Id<21>>* p, int a) { delete p; return a; }
int f2b(B<Id<21>>* a, B<Id<22>>* b) { delete a; delete b; return 1; }
int f2b2(B<Id<22>>* a, B<Id<21>>* b) { delete a; delete b; return 2; }
B<Id<21>>* idp(B<Id<21>>* p) { return p; }
int wrap(int x) { return x + 1000; }
";

fn write_transform(t: &Tree, rel: &str, src: &str) -> PathBuf {
    t.write(rel, src);
    t.path(rel)
}

fn replace_arg_script(fn_name: &str, arg_idx: usize, replacement: &str) -> String {
    format!(
        r#"#include <slip/meta.h>
using namespace slip;
consteval void transform() {{
  for (info e : lookup("{fn_name}")) {{
    if (!is_function(e)) continue;
    for (info call : calls_to(e)) {{
      auto args = arguments_as_written(call);
      if (args.size() <= {arg_idx}) continue;
      range ar = extent_of(args[{arg_idx}]);
      if (is_editable(ar)) {{
        group g = new_group();
        replace(ar, text("{replacement}"), {{.atomic = g}});
        expect_changed(call, "arg_replaced");
      }} else {{
        report(call, severity::review, "not_editable");
      }}
    }}
  }}
}}
"#
    )
}

fn swap_args_script(fn_name: &str, swap_to: &str) -> String {
    format!(
        r#"#include <slip/meta.h>
using namespace slip;
consteval void transform() {{
  info to;
  for (info e : lookup("{swap_to}")) {{
    if (is_function(e)) {{ to = e; break; }}
  }}
  for (info e : lookup("{fn_name}")) {{
    if (!is_function(e)) continue;
    for (info call : calls_to(e)) {{
      auto args = arguments_as_written(call);
      if (args.size() != 2) continue;
      range nr = extent_of(callee_reference_of(call));
      range a0 = extent_of(args[0]);
      range a1 = extent_of(args[1]);
      if (is_editable(extent_of(call)) && is_editable(nr) && is_editable(a0) && is_editable(a1)) {{
        group g = new_group();
        replace(nr, spell(to), {{.atomic = g}});
        replace(a0, copy(a1), {{.atomic = g}});
        replace(a1, copy(a0), {{.atomic = g}});
        expect_changed(call, "swapped");
      }} else {{
        report(call, severity::review, "not_editable");
      }}
    }}
  }}
}}
"#
    )
}

fn wrap_call_script(fn_name: &str) -> String {
    format!(
        r#"#include <slip/meta.h>
using namespace slip;
consteval void transform() {{
  for (info e : lookup("{fn_name}")) {{
    if (!is_function(e)) continue;
    for (info call : calls_to(e)) {{
      range cr = extent_of(call);
      if (is_editable(cr)) {{
        group g = new_group();
        replace(cr, cat(text("wrap("), copy(cr), text(")")), {{.atomic = g}});
        expect_changed(call, "wrapped");
      }} else {{
        report(call, severity::review, "not_editable");
      }}
    }}
  }}
}}
"#
    )
}

fn unwrap_call_script(fn_name: &str) -> String {
    format!(
        r#"#include <slip/meta.h>
using namespace slip;
consteval void transform() {{
  for (info e : lookup("{fn_name}")) {{
    if (!is_function(e)) continue;
    for (info call : calls_to(e)) {{
      auto args = arguments_as_written(call);
      if (args.size() != 1) continue;
      range cr = extent_of(call);
      range ar = extent_of(args[0]);
      if (is_editable(cr) && is_editable(ar)) {{
        group g = new_group();
        replace(cr, copy(ar), {{.atomic = g}});
        expect_changed(call, "unwrapped");
      }} else {{
        report(call, severity::review, "not_editable");
      }}
    }}
  }}
}}
"#
    )
}

struct CaseRun {
    tree: Tree,
    reduce: Out,
    check: Option<Out>,
    edits_count: usize,
    state: SetState,
    candidate_patch: Option<String>,
}

fn run_case(tag: &str, body: &str, transform_src: &str) -> CaseRun {
    let t = Tree::new(tag);
    t.write("src/m.cpp", &format!("{PREAMBLE}int main() {{ int a = 3; {body} }}\n"));
    t.db(&[("src/m.cpp", "-std=c++20")]);
    let tf = write_transform(&t, "t.cpp", transform_src);
    let plan = t.plan();
    let map = t.slip(
        &[
            "map",
            "--plan",
            &plan,
            "--transform",
            tf.to_str().unwrap(),
            "--owned",
            "src",
            "--store",
            "store",
            "-j",
            "1",
        ],
        &[],
    );
    assert_eq!(map.code(), Some(0), "{tag} map failed: {map:?}");
    let reduce = t.slip(&["reduce", "--plan", &plan, "--round", "1", "--store", "store"], &[]);
    let edits_id = reduce.id("edits");
    let set = t.edit_set(&edits_id);
    let cand_path = t.path("cand.patch");
    let check = (set.state == SetState::Accepted).then(|| {
        t.slip(
            &[
                "check",
                "--plan",
                &plan,
                "--round",
                "1",
                "--edits",
                &edits_id,
                "--store",
                "store",
                "--candidate-patch",
                cand_path.to_str().unwrap(),
                "--relative-to",
                "src",
            ],
            &[],
        )
    });
    let candidate_patch = std::fs::read_to_string(&cand_path).ok();
    CaseRun {
        tree: t,
        reduce,
        check,
        edits_count: set.edits.len(),
        state: set.state,
        candidate_patch,
    }
}

/// Known limit (owner: front-end expression-range unit): `replace_arg` and
/// `swap_args` on braced-temporary arguments (`f(C{C{}})`, `f(a, C{(C{})})`,
/// `f(C{(C{})}.n)`) are stopped as `not_editable` with zero edits emitted.
#[test]
fn known_limit_braced_temp_arguments_are_not_editable_in_replace_and_swap() {
    let cases = [
        ("ser-ra-cc", "return f1(C{C{}});", replace_arg_script("f1", 0, "C(9)")),
        ("ser-ra-acpc", "return f2(a, C{(C{})});", replace_arg_script("f2", 1, "C(9)")),
        ("ser-sw-acpc", "return f2(a, C{(C{})});", swap_args_script("f2", "f2c")),
        ("ser-ra-cpcn", "return f1n(C{(C{})}.n);", replace_arg_script("f1n", 0, "9")),
        ("ser-sw-cpcn", "return f2n(a, C{(C{})}.n);", swap_args_script("f2n", "f2n")),
    ];
    for (tag, body, script) in cases {
        let r = run_case(tag, body, &script);
        assert_eq!(r.state, SetState::Refused, "{tag}: expected refused edit set");
        assert_eq!(r.reduce.code(), Some(1), "{tag}: {:?}", r.reduce);
        assert!(
            r.reduce.stdout.contains("not_editable"),
            "{tag}: expected not_editable review report, got: {:?}",
            r.reduce
        );
        assert_eq!(r.edits_count, 0, "{tag}: expected zero edits emitted");
    }
}

/// Known limit (owner: front-end expression-range unit): short ranges on
/// `new B<Id<21>>` without an initializer and on member calls with braced
/// temporary receivers emit an edit that leaves a stray delimiter; `slip check`
/// refuses every one of them with `not_parsed 1`.
#[test]
fn known_limit_short_ranges_emit_edits_refused_as_not_parsed_by_check() {
    let cases = [
        ("ser-ra-newb", "return f1p(new B<Id<21>>);", replace_arg_script("f1p", 0, "nullptr")),
        ("ser-ra-anewb", "return f2p(a, new B<Id<21>>);", replace_arg_script("f2p", 1, "nullptr")),
        ("ser-sw-anewb", "return f2p(a, new B<Id<21>>);", swap_args_script("f2p", "f2p2")),
        ("ser-wc-ccm", "return C{C{}}.m();", wrap_call_script("C::m")),
        ("ser-wc-cpcm", "return C{(C{})}.m();", wrap_call_script("C::m")),
        ("ser-wc-cpcg", "return C{(C{})}.g(C{C{}});", wrap_call_script("C::g")),
        ("ser-uw-newb", "return f1p(idp(new B<Id<21>>));", unwrap_call_script("idp")),
    ];
    for (tag, body, script) in cases {
        let r = run_case(tag, body, &script);
        assert_eq!(r.state, SetState::Accepted, "{tag}: edit set should be accepted");
        assert!(r.edits_count > 0, "{tag}: expected edit emitted");
        let check = r.check.as_ref().expect("check ran");
        assert_eq!(check.code(), Some(1), "{tag}: check must refuse: {check:?}");
        assert!(check.has_line("state not_verified"), "{tag}: {check:?}");
        assert!(
            check.stdout.contains("not_parsed 1,"),
            "{tag}: expected not_parsed 1 in check output: {check:?}"
        );
    }
}

/// Known limit (owner: front-end expression-range unit): `swap_args` on
/// `f2b(new B<Id<21>>, new B<Id<22>>)` produces valid, expected text ONLY BY
/// ACCIDENT. Both argument ranges are short by their trailing `>`
/// (`new B<Id<21>` and `new B<Id<22>`), so swapping the two short ranges leaves
/// each unreplaced trailing `>` immediately after the other swapped-in
/// argument, yielding `f2b2(new B<Id<22>>, new B<Id<21>>)`.
#[test]
fn known_limit_swap_args_on_two_new_nested_template_ids_succeeds_by_accident() {
    let r = run_case(
        "ser-sw-two-newb",
        "return f2b(new B<Id<21>>, new B<Id<22>>);",
        &swap_args_script("f2b", "f2b2"),
    );
    assert_eq!(r.state, SetState::Accepted);
    let check = r.check.as_ref().expect("check ran");
    assert_eq!(check.code(), Some(0), "{check:?}");
    assert!(check.has_line("state verified"), "{check:?}");
    let result_id = check.id("result");
    let apply = r.tree.slip(&["apply", "--result", &result_id, "--write", "--store", "store"], &[]);
    assert_eq!(apply.code(), Some(0), "{apply:?}");
    let after = r.tree.read("src/m.cpp");
    assert!(
        after.contains("return f2b2(new B<Id<22>>, new B<Id<21>>);"),
        "expected accidental valid swap text, got:\n{after}"
    );
}

/// Controls: shapes without the front-end short-range defect (`C((C{}))`,
/// aggregate `G{G{}}`, `B<Id<21>>()`, `new B<Id<21>>()`, `C((C{})).m()`) are
/// editable, produce zero `not_parsed` observers, and rewrite cleanly.
#[test]
fn short_expr_range_controls_parse_and_rewrite_cleanly() {
    let cases = [
        (
            "ser-ctrl-cpc",
            "return f1(C((C{})));",
            replace_arg_script("f1", 0, "C(9)"),
            "+int main() { int a = 3; return f1(C(9)); }",
        ),
        (
            "ser-ctrl-gg",
            "return f1g(G{G{}});",
            replace_arg_script("f1g", 0, "G{9}"),
            "+int main() { int a = 3; return f1g(G{9}); }",
        ),
        (
            "ser-ctrl-bp",
            "return f1b(B<Id<21>>());",
            replace_arg_script("f1b", 0, "B<Id<21>>{}"),
            "+int main() { int a = 3; return f1b(B<Id<21>>{}); }",
        ),
        (
            "ser-ctrl-newbp",
            "return f1p(new B<Id<21>>());",
            replace_arg_script("f1p", 0, "nullptr"),
            "+int main() { int a = 3; return f1p(nullptr); }",
        ),
        (
            "ser-ctrl-cpcm",
            "return C((C{})).m();",
            wrap_call_script("C::m"),
            "+int main() { int a = 3; return wrap(C((C{})).m()); }",
        ),
    ];
    for (tag, body, script, want_line) in cases {
        let r = run_case(tag, body, &script);
        assert_eq!(r.state, SetState::Accepted, "{tag}");
        assert!(r.edits_count > 0, "{tag}");
        let check = r.check.as_ref().expect("check ran");
        assert!(
            check.stdout.contains("not_parsed 0,"),
            "{tag}: control must parse cleanly: {check:?}"
        );
        let patch = r.candidate_patch.unwrap_or_default();
        assert!(patch.contains(want_line), "{tag}: expected `{want_line}` in patch:\n{patch}");
    }
}

#[path = "zz_short_range_compose.rs"]
mod zz_short_range_compose;
