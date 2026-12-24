//! Probes: text composed from a short range that still parses, with a token
//! moved or lost.
use super::*;
use crate::{oracle, proc};

const DECLS: &str = "int go(); return go(); }
struct Base { int n; };
template<class T, int N = 0> struct B2 : Base { B2() { n = N; } B2(const void*) { n = 50; } };
int h(Base* p, int k = 0) { return p->n * 10 + k; }
int h2(Base* p, int k = 0) { return p->n * 10 + k; }
Base* idq(Base* p) { return p; }
int hs(int k, Base* p) { return p->n * 10 + k; }
int hs2(Base* p, int k = 0) { return p->n * 10 + k; }
int chk(bool b) { return b ? 1 : 2; }
int chk2(bool b) { return b ? 1 : 2; }
struct Q; struct P { int w = 5; P() {} P(const P&) = default; P(const Q&); int kp() const { return w; } int kq() const { return w; } };
struct Q { int w = 6; Q() {} Q(const Q&) = default; Q(const P&) : w(80) {} int kp() const { return w; } int kq() const { return w; } };
inline P::P(const Q&) : w(90) {}
int sum(int x) { return x; }
int sum2(int x) { return x; }
struct X { int w = 5; X() {} X(const X&) = default; X(const C&) : w(90) {} int k() const { return w; } };
struct Y { int v = 1; Y() {} Y(const Y&) = default; Y(const X&) : v(70) {} int k2() const { return v; } };
";

fn script(body: &str, changed: bool) -> String {
    let changed = if changed { "expect_changed(call, \"p\");" } else { "" };
    format!(
        "#include <slip/meta.h>\nusing namespace slip;\nconsteval void transform() {{\n{}\n}}\n",
        body.replace("@CHANGED", changed)
    )
}

const APPEND: &str = r#"for (info e : lookup("h")) for (info call : calls_to(e)) {
  auto args = arguments_as_written(call);
  range ar = extent_of(args[0]);
  if (!is_editable(ar)) { report(call, severity::review, "not_editable"); continue; }
  replace(ar, cat(copy(ar), text(", 7")));
  @CHANGED
}"#;
/// `h(x)` becomes `h2(x, 7)`: the callee renamed and an argument appended.
const RENAME_APPEND: &str = r#"info to;
for (info e : lookup("h2")) to = e;
for (info e : lookup("h")) for (info call : calls_to(e)) {
  auto args = arguments_as_written(call);
  range ar = extent_of(args[0]);
  if (!is_editable(ar)) { report(call, severity::review, "not_editable"); continue; }
  group g = new_group();
  replace(extent_of(callee_reference_of(call)), spell(to), {.atomic = g});
  replace(ar, cat(copy(ar), text(", 7")), {.atomic = g});
  @CHANGED
}"#;
/// `chk(idq(x) ...)` becomes `chk2(x ...)`.
const RENAME_UNWRAP: &str = r#"info to; info inner;
for (info e : lookup("chk2")) to = e;
for (info e : lookup("idq")) for (info c : calls_to(e)) inner = c;
for (info e : lookup("chk")) for (info call : calls_to(e)) {
  range ar = extent_of(arguments_as_written(inner)[0]); range cr = extent_of(inner);
  if (!is_editable(ar) || !is_editable(cr)) { report(call, severity::review, "not_editable"); continue; }
  group g = new_group();
  replace(extent_of(callee_reference_of(call)), spell(to), {.atomic = g});
  replace(cr, copy(ar), {.atomic = g});
  @CHANGED
}"#;
/// `sum(a + b)` becomes `sum2(b + a)`.
const RENAME_SWAP: &str = r#"info to, one, two;
for (info e : lookup("sum2")) to = e;
for (info e : lookup("P::kp")) for (info c : calls_to(e)) one = c;
for (info e : lookup("Q::kq")) for (info c : calls_to(e)) two = c;
for (info e : lookup("sum")) for (info call : calls_to(e)) {
  range a = extent_of(one), b = extent_of(two);
  if (!is_editable(a) || !is_editable(b)) { report(call, severity::review, "not_editable"); continue; }
  group g = new_group();
  replace(extent_of(callee_reference_of(call)), spell(to), {.atomic = g});
  replace(a, copy(b), {.atomic = g});
  replace(b, copy(a), {.atomic = g});
  @CHANGED
}"#;
const UNWRAP: &str = r#"for (info e : lookup("idq")) for (info call : calls_to(e)) {
  auto args = arguments_as_written(call);
  range ar = extent_of(args[0]); range cr = extent_of(call);
  if (!is_editable(ar) || !is_editable(cr)) { report(call, severity::review, "not_editable"); continue; }
  replace(cr, copy(ar));
  @CHANGED
}"#;
const SWAP_OPERANDS: &str = r#"info one, two;
for (info e : lookup("X::k")) for (info call : calls_to(e)) one = call;
for (info e : lookup("Y::k2")) for (info call : calls_to(e)) two = call;
range a = extent_of(one), b = extent_of(two);
if (!is_editable(a) || !is_editable(b)) { report(one, severity::review, "not_editable"); return; }
group g = new_group();
replace(a, copy(b), {.atomic = g});
replace(b, copy(a), {.atomic = g});
info call = one;
@CHANGED"#;

fn probe(tag: &str, code: &str, body: &str) {
    probe_with(tag, code, &|changed| script(body, changed));
}

fn probe_with(tag: &str, code: &str, make: &dyn Fn(bool) -> String) {
    for changed in [false, true] {
        let tag = format!("zz-{tag}-{changed}");
        let r = run_case(&tag, &format!("{DECLS}int go() {{ {code}"), &make(changed));
        println!("==== {tag}: state {:?} edits {}", r.state, r.edits_count);
        println!("{}", r.candidate_patch.clone().unwrap_or_default());
        let Some(check) = &r.check else {
            println!("{}", r.reduce.stdout);
            continue;
        };
        println!("check code {:?}\n{}", check.code(), check.stdout);
        if check.code() == Some(0) {
            let id = check.id("result");
            let before = r.tree.read("src/m.cpp");
            let apply =
                r.tree.slip(&["apply", "--result", &id, "--write", "--store", "store"], &[]);
            println!("apply {:?}", apply.code());
            let after = r.tree.read("src/m.cpp");
            for (which, text) in [("before", &before), ("after", &after)] {
                r.tree.write(&format!("v/{which}.cpp"), text);
                println!("{which}: {}", text.lines().last().unwrap());
            }
            println!("KEEP {}", r.tree.path("v").display());
            for name in ["clang++-19", "g++-13"] {
                for which in ["before", "after"] {
                    let out = r.tree.path(&format!("v/{which}-{name}"));
                    let mut c = if name == "g++-13" {
                        oracle::find_subject(&[name]).unwrap().command()
                    } else {
                        oracle::oracle().compile()
                    };
                    c.env("PATH", std::env::var_os("PATH").unwrap());
                    let o = c
                        .args(["-std=c++20", "-w"])
                        .arg(r.tree.path(&format!("v/{which}.cpp")))
                        .arg("-o")
                        .arg(&out)
                        .output()
                        .unwrap();
                    let code =
                        o.status.success().then(|| proc::program(&out).status().unwrap().code());
                    println!(
                        "VALUE {tag} {name} {which}: {code:?} {}",
                        String::from_utf8_lossy(&o.stderr)
                    );
                }
            }
        }
    }
}

#[test]
fn zz_append_argument() {
    probe("append", "return h(new B2<Id<21>>);", APPEND);
}
#[test]
fn zz_append_argument_control() {
    probe("append-ctl", "return h(new B2<Id<21>>());", APPEND);
}
#[test]
fn zz_rename_append() {
    probe("rename-append", "return h(new B2<Id<21>>);", RENAME_APPEND);
}
#[test]
fn zz_rename_append_control() {
    probe("rename-append-ctl", "return h(new B2<Id<21>>());", RENAME_APPEND);
}
#[test]
fn zz_rename_append_both_used() {
    let code = "B2<Id<21>> x; B2<Id<21>, 7> y; return x.n * 0 + y.n * 0 + h(new B2<Id<21>>);";
    probe("rename-append-used", code, RENAME_APPEND);
}
/// The swap script of the pins, unchanged, with a template of two parameters.
#[test]
fn zz_more_pinned_swap() {
    let code = "B2<Id<21>> x; B2<Id<21>, 7> y; return x.n * 0 + y.n * 0 + hs(7, new B2<Id<21>>);";
    probe_with("pinned-swap", code, &|_| swap_args_script("hs", "hs2"));
}
#[test]
fn zz_more_pinned_swap_control() {
    let code = "B2<Id<21>> x; B2<Id<21>, 7> y; return x.n * 0 + y.n * 0 + hs(7, new B2<Id<21>>());";
    probe_with("pinned-swap-ctl", code, &|_| swap_args_script("hs", "hs2"));
}
#[test]
fn zz_more_lost() {
    let code = "Base* q = (Base*)-1; B2<Id<21>> x; B2<Id<21>> y(q); return x.n * 0 + y.n * 0 + chk(idq(new B2<Id<21>>) > (q));";
    probe("lost", code, RENAME_UNWRAP);
}
#[test]
fn zz_more_receivers() {
    probe("receivers", "return sum(P{P{}}.kp() + Q{Q{}}.kq());", RENAME_SWAP);
}
#[test]
fn zz_more_receivers_paren() {
    probe("receivers-p", "return sum(P{(P{})}.kp() + Q{(Q{})}.kq());", RENAME_SWAP);
}
#[test]
fn zz_unwrap_before_greater() {
    probe("unwrap", "Base* q = (Base*)-1; return (idq(new B2<Id<21>>) > (q)) ? 1 : 0;", UNWRAP);
}
#[test]
fn zz_swap_operands() {
    probe("swapop", "return X{X{}}.k() * 2 + Y{Y{}}.k2();", SWAP_OPERANDS);
}
#[test]
fn zz_swap_operands_paren() {
    probe("swapop-p", "return X{(X{})}.k() * 2 + Y{(Y{})}.k2();", SWAP_OPERANDS);
}

/// Images which `slip check` accepts and `slip apply` writes today although a
/// short range displaced or lost a token. Each `wrong` text must go away.
#[test]
fn zz_known_wrong_published_texts() {
    let two = "B2<Id<21>> x; B2<Id<21>, 7> y; return x.n * 0 + y.n * 0 + ";
    let lost = "Base* q = (Base*)-1; B2<Id<21>> x; B2<Id<21>> y(q); return x.n * 0 + y.n * 0 + ";
    for (tag, code, transform, wrong) in [
        (
            "kw-swap",
            format!("{two}hs(7, new B2<Id<21>>);"),
            swap_args_script("hs", "hs2"),
            "hs2(new B2<Id<21>, 7>);",
        ),
        (
            "kw-append",
            format!("{two}h(new B2<Id<21>>);"),
            script(RENAME_APPEND, true),
            "h2(new B2<Id<21>, 7>);",
        ),
        (
            "kw-lost",
            format!("{lost}chk(idq(new B2<Id<21>>) > (q));"),
            script(RENAME_UNWRAP, true),
            "chk2(new B2<Id<21> > (q));",
        ),
        (
            "kw-receivers",
            "return sum(P{P{}}.kp() + Q{Q{}}.kq());".to_owned(),
            script(RENAME_SWAP, true),
            "sum2(P{Q{}}.kq() + Q{P{}}.kp());",
        ),
    ] {
        let r = run_case(&format!("zz-{tag}"), &format!("{DECLS}int go() {{ {code}"), &transform);
        let check = r.check.as_ref().unwrap();
        assert_eq!(check.code(), Some(0), "{tag}: {check:?}");
        assert!(check.has_line("state verified_by_outcome"), "{tag}: {check:?}");
        let id = check.id("result");
        let apply = r.tree.slip(&["apply", "--result", &id, "--write", "--store", "store"], &[]);
        assert_eq!(apply.code(), Some(0), "{tag}: {apply:?}");
        assert!(r.tree.read("src/m.cpp").contains(wrong), "{tag}");
    }
}
