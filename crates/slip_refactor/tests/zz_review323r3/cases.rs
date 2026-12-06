//! Re-check 323r3 probes: further side-S (retained) declarator shapes written
//! uncertified after FR2 dropped the side-S arm. A glued image must never be
//! verify-accepted.
use super::{case_exits, converge, engine, engine_text, one};

const OWN: &str = "using StringRef = int;
template <class T> struct Box { T v; };
namespace legacy { inline int stays() { return 0; } }
";

fn run(tag: &str, source: &str, policy: &str) {
    let done = converge(tag, &[("m.cpp", source)], &one("m.cpp"), policy);
    let e = engine(&done);
    let image = if e.edited { engine_text(&done, "m.cpp") } else { String::new() };
    let exits = case_exits(&done, &["m.cpp"]);
    let refusals: Vec<String> = e
        .refusals
        .iter()
        .map(|r| {
            let (reason, at) = r.split_once(' ').unwrap();
            let span = at.split_once('+').unwrap().1;
            let lo: usize = span.split_once("..").unwrap().0.parse().unwrap();
            let tail: String = source[lo..].chars().take(24).collect();
            format!("{reason} @{lo} `{}`", tail.replace('\n', "|"))
        })
        .collect();
    eprintln!(
        "ZZR3 {tag}: accepted={} edited={} clang_ok={} verified={:?} exits={exits:?} refusals={refusals:?}\nZZR3-IMAGE {tag}:\n{}\nZZR3-END",
        e.accepted, e.edited, e.clang_ok, e.verified, image
    );
    if e.accepted && e.verified == Some(true) {
        assert!(e.clang_ok, "WA {tag}: verify accepted an image clang rejects:\n{image}");
        assert_eq!(exits.0, exits.1, "WA {tag}: verified image exits differently:\n{image}");
    }
}

fn body(types: &str, decls: &str, defs: &str, main: &str) -> String {
    format!(
        "{OWN}{types}\nnamespace legacy {{ struct Z {{ int v = 0; }}; namespace vfs {{ struct X {{ int v = 7; }}; {decls} }} }}\nusing namespace legacy;\nint z() {{ return Z{{}}.v; }}\n{defs}\nint main() {{ {main} }}\n"
    )
}

const F: &str = "stay legacy::stays\nstay legacy::vfs::f";

#[test]
fn zz323r3_s5_decltype_return() {
    run("s5", &body("", "decltype(0) f();", "decltype(0) vfs::f() { return 7; }", "return vfs::f() - 7 + z() + stays();"), F);
}
#[test]
fn zz323r3_s6_nested_template_return() {
    run("s6", &body("", "Box<Box<int>> f();", "Box<Box<int>> vfs::f() { return {{7}}; }", "return vfs::f().v.v - 7 + z() + stays();"), F);
}
#[test]
fn zz323r3_s7_function_template() {
    run("s7", &body("", "template <class T> Box<T> f(T);", "template <class T> Box<T> vfs::f(T t) { return {t}; }", "return vfs::f(7).v - 7 + z() + stays();"), F);
}
#[test]
fn zz323r3_s8_trailing_return_control() {
    run("s8", &body("", "auto f() -> Box<int>;", "auto vfs::f() -> Box<int> { return {7}; }", "return vfs::f().v - 7 + z() + stays();"), F);
}
#[test]
fn zz323r3_s9_staying_class_method() {
    run("s9", &body("", "struct Y { StringRef get(); };", "StringRef vfs::Y::get() { return 7; }", "return vfs::Y{}.get() - 7 + z() + stays();"), "stay legacy::stays\nstay legacy::vfs::Y");
}
#[test]
fn zz323r3_s10_staying_static_data_member() {
    run("s10", &body("", "struct Y { static StringRef s; };", "StringRef vfs::Y::s = 7;", "return vfs::Y::s - 7 + z() + stays();"), "stay legacy::stays\nstay legacy::vfs::Y");
}
#[test]
fn zz323r3_s11_operator() {
    run("s11", &body("", "Box<int> operator+(X, X);", "Box<int> vfs::operator+(vfs::X a, vfs::X b) { return {a.v + b.v}; }", "return (vfs::X{} + vfs::X{}).v - 14 + z() + stays();"), "stay legacy::stays\nstay legacy::vfs::operator+");
}
#[test]
fn zz323r3_s12_elaborated_struct_return() {
    run("s12", &body("struct T { int v = 7; };", "struct ::T f();", "struct T vfs::f() { return {}; }", "return vfs::f().v - 7 + z() + stays();"), F);
}
#[test]
fn zz323r3_s13_type_with_nested_legacy() {
    run("s13", &body("struct S { struct legacy { struct vfs { static int f(); }; }; int v = 7; };", "S f();", "S vfs::f() { return {}; }\nint S::legacy::vfs::f() { return 0; }", "return vfs::f().v - 7 + S::legacy::vfs::f() + z() + stays();"), F);
}
#[test]
fn zz323r3_s14_const_qualified_template_return() {
    run("s14", &body("", "const Box<int> f();", "const Box<int> vfs::f() { return {7}; }", "return vfs::f().v - 7 + z() + stays();"), F);
}
#[test]
fn zz323r3_s15_inline_variable_template() {
    run("s15", &body("", "template <class T> extern Box<T> w;", "template <class T> Box<T> vfs::w{7};", "return vfs::w<int>.v - 7 + z() + stays();"), "stay legacy::stays\nstay legacy::vfs::w");
}
