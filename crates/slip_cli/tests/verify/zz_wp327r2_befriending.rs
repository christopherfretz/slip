//! Review probes (round 2) for WP-327: a prototype parameter written inside a
//! class that befriends a function template specialisation. Main reports a
//! changed binding (`L` -> `R`, both `int`) through T5 on the class's unit;
//! the fix keeps T5 when the parameter's recorded context is the befriending
//! class. Each shape below changes one written binding and must not verify,
//! unless it also verifies on main (those are listed as parity controls).

use super::{Fixture, Value, declare, get, groups, image, oracle, proc, run_bounded, states, str_at};

fn verify_pair(name: &str, pre: &str, post: &str) -> Value {
    let fixture = Fixture::new(name);
    fixture.both("dep.h", "");
    fixture.write("s/main.cpp", pre);
    fixture.write("post/main.cpp", post);
    fixture.db(&["main.cpp"]);
    for dir in ["s", "post"] {
        let binary = fixture.path(dir).join("program");
        let mut clang = oracle::oracle().link();
        clang.current_dir(fixture.path(dir)).args(["-std=c++17", "main.cpp", "-o"]).arg(&binary);
        let built = run_bounded(clang);
        assert_eq!(built.code(), Some(0), "{dir}: {built:?}");
        let ran = run_bounded(proc::built(&binary));
        assert_eq!(ran.code(), Some(0), "{dir}: {ran:?}");
    }
    let plan = fixture.parse();
    fixture.write("relocation.txt", "relocate legacy => :: acme\n");
    let mut paths = Vec::new();
    let mut args = image(&fixture, &mut paths);
    let mut declaration = args.clone();
    declaration.extend(["--owned", "s", "--readonly", "s/dep.h"]);
    let declared = declare(&fixture, &plan, "relocation.txt", &declaration);
    assert_eq!(declared.code(), Some(0), "{declared:?}");
    args.extend(["--declared", "d.decl", "--locate", "16"]);
    fixture.verify_report(&plan, &args).1
}

fn describe(report: &Value) -> String {
    let what: Vec<String> = get(report, "findings.groups")
        .as_array()
        .unwrap()
        .iter()
        .map(|g| format!("{} {}", str_at(g, "kind"), str_at(g, "name")))
        .collect();
    format!("verdict {} states {:?} groups {what:?}", str_at(report, "verdict"), states(report))
}

/// `body` is the class body after the friend; `pre` moves whole from
/// `legacy` to `acme`; `post` also changes `from` -> `to`.
fn seen(name: &str, head: &str, body: &str, tail: &str, use_: &str, from: &str, to: &str) {
    let pre = format!(
        "int one(int) {{ return 1; }}\nnamespace legacy {{ using L = int; using R = int; template<class T> void ftn(T) {{}}\n{head} {{ friend void ftn<>(int); {body} }};\n{tail} }}\nint main() {{ {use_} }}\n"
    );
    assert!(pre.contains(from), "{name}: probe text");
    let moved = pre.replace("legacy", "acme");
    let same = verify_pair(&format!("{name}-same"), &pre, &moved);
    eprintln!("PROBE {name} same: {}", describe(&same));
    let post = pre.replace(from, to).replace("legacy", "acme");
    let report = verify_pair(name, &pre, &post);
    eprintln!("PROBE {name} changed: {}", describe(&report));
    assert_eq!(str_at(&same, "verdict"), "verified", "{name}: unchanged move must verify");
    assert_ne!(str_at(&report, "verdict"), "verified", "{name}: a changed binding verified");
    assert!(!groups(&report).is_empty(), "{name}");
}

macro_rules! probes {
    ($($shape:ident: $head:literal, $body:literal, $tail:literal, $use_:literal, $from:literal => $to:literal;)*) => {
        mod zz_befriending {
            $(#[test] fn $shape() { super::seen(concat!("zz327r2-", stringify!($shape)), $head, $body, $tail, $use_, $from, $to); })*
        }
    };
}

probes! {
    static_member: "struct FN", "static inline int (*sp)(L) = one;", "", "return legacy::FN::sp(0) != 1;", "(*sp)(L)" => "(*sp)(R)";
    member_partial: "struct FN", "template<class> struct T; template<class X> struct T<X (*)(L)> { static constexpr int v = 1; };", "", "return legacy::FN::T<int (*)(int)>::v != 1;", "X (*)(L)" => "X (*)(R)";
    default_targ: "struct FN", "template<class P = int (*)(L)> static int call(P p) { return p(1); }", "", "return legacy::FN::call<>(one) != 1;", "int (*)(L)" => "int (*)(R)";
    trailing_return: "struct FN", "static auto get() -> int (*)(L) { return one; }", "", "return legacy::FN::get()(0) != 1;", "int (*)(L)" => "int (*)(R)";
    local_typedef: "struct FN", "static int m() { typedef int (*T)(L); T t = one; return t(0); }", "", "return legacy::FN::m() != 1;", "(*T)(L)" => "(*T)(R)";
    out_of_line_method: "struct FN", "static int m(int (*f)(L));", "inline int FN::m(int (*f)(L)) { return f(1); }", "return legacy::FN::m(one) != 1;", "(*f)(L)" => "(*f)(R)";
    out_of_line_decl_only: "struct FN", "static int m(int (*f)(L));", "inline int FN::m(int (*f)(int)) { return f(1); }", "return legacy::FN::m(one) != 1;", "(*f)(L)" => "(*f)(R)";
    nested_member_class: "struct FN", "struct In { int (*cb)(L); };", "", "legacy::FN::In i{one}; return i.cb(0) != 1;", "(*cb)(L)" => "(*cb)(R)";
    nonspec_friend: "struct FN", "friend int g(int (*f)(L)) { return f(1); }", "int g(int (*f)(L));", "return legacy::g(one) != 1;", "(*f)(L)" => "(*f)(R)";
    member_nttp: "struct FN", "template<int (*F)(L)> static int run() { return F(1); }", "", "return legacy::FN::run<one>() != 1;", "(*F)(L)" => "(*F)(R)";
    class_template: "template<class U> struct FN", "int (*cb)(L);", "", "legacy::FN<int> f{one}; return f.cb(0) != 1;", "(*cb)(L)" => "(*cb)(R)";
    member_typedef: "struct FN", "typedef int (*Fn)(L);", "", "legacy::FN::Fn f = one; return f(0) != 1;", "(*Fn)(L)" => "(*Fn)(R)";
    default_arg_param: "struct FN", "static int m(int (*f)(L) = one) { return f(1); }", "", "return legacy::FN::m() != 1;", "(*f)(L)" => "(*f)(R)";
    class_static_assert: "struct FN", "static_assert(sizeof(int (*)(L)) == sizeof(void *), \"\"); int x;", "", "legacy::FN f{1}; return f.x != 1;", "(*)(L)" => "(*)(R)";
    member_alignas: "struct FN", "alignas(sizeof(int (*)(L))) int x;", "", "legacy::FN f{1}; return f.x != 1;", "(*)(L)" => "(*)(R)";
    union_field: "union FN", "int (*cb)(L);", "", "legacy::FN f{one}; return f.cb(0) != 1;", "(*cb)(L)" => "(*cb)(R)";
    method_lambda: "struct FN", "static int m() { auto l = [](int (*f)(L)) { return f(1); }; return l(one); }", "", "return legacy::FN::m() != 1;", "(*f)(L)" => "(*f)(R)";
    doubly_nested_field: "struct FN", "int (*(*cb)(L))(int);", "inline int (*pick(int))(int) { return one; }", "legacy::FN f{legacy::pick}; return f.cb(0)(0) != 1;", "(*cb)(L)" => "(*cb)(R)";
    anon_union_field: "struct FN", "union { int (*cb)(L); long pad; };", "", "legacy::FN f{{one}}; return f.cb(0) != 1;", "(*cb)(L)" => "(*cb)(R)";
    anon_struct_field: "struct FN", "struct { int (*cb)(L); } s;", "", "legacy::FN f{{one}}; return f.s.cb(0) != 1;", "(*cb)(L)" => "(*cb)(R)";
    qualified_friend_nested: "struct FN", "friend void legacy::ftn<>(void (*)(int (*)(L)));", "", "return 0;", "(*)(L)" => "(*)(R)";
    friend_spec_nested_changed: "struct FN", "friend void ftn<>(void (*)(int (*)(L)));", "", "return 0;", "(*)(L)" => "(*)(R)";
}
