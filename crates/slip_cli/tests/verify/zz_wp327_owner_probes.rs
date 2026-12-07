//! Review probes for WP-327: each Kiln WP-4702 prototype-owner shape, with
//! one written binding changed between two aliases of the same type, must not
//! verify. Unchanged split namespaces should verify.
//!
//! `zz_changed::befriending_field` and `zz_changed::befriending_method` fail
//! at the WP-327 head: main reports the change on `legacy::FN::<operands>`
//! (T5, every entry of the befriending class's unit); the head moves the rows
//! to the member's unit, where no trigger writes them, and verifies.
//! (`field`, `class_method`, `catch_clause`, `template_arg_type` and
//! `folded_class_field` verify a changed binding on main and head alike: a
//! class or function context gets no trigger; they are only split controls.)

use super::{Fixture, Value, declare, get, groups, image, oracle, proc, run_bounded, states, str_at};

fn verify_pair(name: &str, dep: &str, pre: &str, post: &str) -> (super::Out, Value) {
    let fixture = Fixture::new(name);
    fixture.both("dep.h", dep);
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
    fixture.verify_report(&plan, &args)
}

fn describe(report: &Value) -> String {
    let what: Vec<String> = get(report, "findings.groups")
        .as_array()
        .unwrap()
        .iter()
        .map(|g| {
            format!(
                "{} {} [{}|{}]",
                str_at(g, "kind"),
                str_at(g, "name"),
                str_at(g, "where.pre.what"),
                str_at(g, "where.post.what")
            )
        })
        .collect();
    format!("verdict {} states {:?} groups {what:?}", str_at(report, "verdict"), states(report))
}

/// `pre` moves whole from `legacy` to `acme`; `post` also changes one
/// written binding `L` -> `R` (both `int`). Verify must not accept it.
fn changed_binding_is_seen(name: &str, pre: &str, from: &str, to: &str) {
    assert!(pre.contains(from), "{name}: probe text");
    let post = pre.replace(from, to).replace("legacy", "acme");
    let (_, report) = verify_pair(name, "", pre, &post);
    eprintln!("PROBE {name}: {}", describe(&report));
    assert_ne!(str_at(&report, "verdict"), "verified", "{name}: a changed binding verified");
    assert!(!groups(&report).is_empty(), "{name}");
}

/// The same shape split: the dependency keeps a `legacy` part with one
/// prototype, the moved part has the probed shape unchanged.
fn split_unchanged_verifies(name: &str, pre: &str) {
    let dep = "namespace legacy { using K = int; using KF = int (*)(K); }";
    let pre = format!("#include \"dep.h\"\n{pre}");
    let post = pre.replace("legacy", "acme").replace("acme::KF", "legacy::KF");
    let (_, report) = verify_pair(name, dep, &pre, &post);
    eprintln!("PROBE {name}: {}", describe(&report));
    assert_eq!(str_at(&report, "verdict"), "verified", "{name}: {}", describe(&report));
}

const ONE: &str = "int one(int) { return 1; }\n";

fn field() -> String {
    format!("namespace legacy {{ using L = int; using R = int; struct Ref {{ int (*cb)(L); }}; }}\n{ONE}int main() {{ legacy::Ref r{{one}}; return r.cb(0) != 1; }}\n")
}
fn partial() -> String {
    format!("namespace legacy {{ using L = int; using R = int; template<class> struct T; template<class X> struct T<X (*)(L)> {{ static constexpr int v = 1; }}; }}\n{ONE}int main() {{ return legacy::T<int (*)(int)>::v != 1; }}\n")
}
fn default_arg() -> String {
    format!("namespace legacy {{ using L = int; using R = int; template<class P = int (*)(L)> int call(P p) {{ return p(1); }} }}\n{ONE}int main() {{ return legacy::call<>(one) != 1; }}\n")
}
fn nested_param() -> String {
    format!("namespace legacy {{ using L = int; using R = int; inline int apply(int (*f)(L)) {{ return f(1); }} }}\n{ONE}int main() {{ return legacy::apply(one) != 1; }}\n")
}
fn nttp() -> String {
    format!("{ONE}namespace legacy {{ using L = int; using R = int; template<int (*F)(L)> struct NT {{ static int run() {{ return F(1); }} }}; }}\nint main() {{ return legacy::NT<one>::run() != 1; }}\n")
}
fn lambda() -> String {
    format!("namespace legacy {{ using L = int; using R = int; inline auto lam = [](int (*f)(L)) {{ return f(1); }}; }}\n{ONE}int main() {{ return legacy::lam(one) != 1; }}\n")
}
fn tag_attribute() -> String {
    "namespace legacy { using L = int; using R = int; struct alignas(sizeof(int (*)(L))) AL { int x; }; }\nint main() { legacy::AL a{1}; return a.x != 1; }\n".to_owned()
}
fn global_typedef() -> String {
    format!("namespace legacy {{ using L = int; using R = int; }}\ntypedef int (*GF)(legacy::L);\n{ONE}int main() {{ GF g = one; return g(0) != 1; }}\n")
}
fn catch_clause() -> String {
    "namespace legacy { using L = int; using R = int; inline int t() { try { throw 0; } catch (int (*)(L)) { return 2; } catch (...) { return 1; } } }\nint main() { return legacy::t() != 1; }\n".to_owned()
}
fn template_arg_type() -> String {
    format!("namespace legacy {{ using L = int; using R = int; template<class> struct Fn; template<class Q, class A> struct Fn<Q(A)> {{ Q (*p)(A); }}; struct H {{ Fn<int(L)> f; }}; }}\n{ONE}int main() {{ legacy::H h{{{{one}}}}; return h.f.p(0) != 1; }}\n")
}
fn doubly_nested() -> String {
    format!("namespace legacy {{ using L = int; using R = int; using DN = int (*(*)(L))(int); }}\n{ONE}int (*pick(int))(int) {{ return one; }}\nint main() {{ legacy::DN d = pick; return d(0)(0) != 1; }}\n")
}
fn class_method() -> String {
    format!("namespace legacy {{ using L = int; using R = int; struct C {{ int m(int (*f)(L)) {{ return f(1); }} }}; }}\n{ONE}int main() {{ legacy::C c; return c.m(one) != 1; }}\n")
}
fn static_assertion() -> String {
    "namespace legacy { using L = int; using R = int; static_assert(sizeof(int (*)(L)) == sizeof(void *), \"\"); }\nint main() {}\n".to_owned()
}
fn variable() -> String {
    format!("{ONE}namespace legacy {{ using L = int; using R = int; inline int (*gv)(L) = one; }}\nint main() {{ return legacy::gv(0) != 1; }}\n")
}
fn inline_namespace() -> String {
    format!("namespace legacy {{ inline namespace v1 {{ using L = int; using R = int; using F = int (*)(L); }} }}\n{ONE}int main() {{ legacy::F f = one; return f(0) != 1; }}\n")
}
fn friend_spec_nested() -> String {
    "namespace legacy { using L = int; using R = int; template<class T> void ftn(T) {} struct FN { friend void ftn<>(void (*)(int (*)(L))); }; }\nint main() {}\n".to_owned()
}
fn befriending_field() -> String {
    format!("namespace legacy {{ using L = int; using R = int; template<class T> void ftn(T) {{}} struct FN {{ friend void ftn<>(int); int (*cb)(L); }}; }}\n{ONE}int main() {{ legacy::FN f{{one}}; return f.cb(0) != 1; }}\n")
}
fn befriending_method() -> String {
    format!("namespace legacy {{ using L = int; using R = int; template<class T> void ftn(T) {{}} struct FN {{ friend void ftn<>(int); int m(int (*f)(L)) {{ return f(1); }} }}; }}\n{ONE}int main() {{ legacy::FN f; return f.m(one) != 1; }}\n")
}
fn folded_class_field() -> String {
    format!("namespace legacy {{ using L = int; using R = int; struct S {{ _BitInt(8) b; int (*cb)(L); }}; }}\n{ONE}int main() {{ legacy::S s{{0, one}}; return s.cb(0) != 1; }}\n")
}

macro_rules! changed {
    ($($shape:ident: $from:literal => $to:literal;)*) => {
        mod zz_changed {
            $(#[test] fn $shape() { super::changed_binding_is_seen(concat!("zz327c-", stringify!($shape)), &super::$shape(), $from, $to); })*
        }
    };
}
macro_rules! split {
    ($($shape:ident,)*) => {
        mod zz_split {
            $(#[test] fn $shape() { super::split_unchanged_verifies(concat!("zz327s-", stringify!($shape)), &super::$shape()); })*
        }
    };
}

// Shapes whose prototype parameter context is the namespace or the
// translation unit: main at 0b7c62cdd reports the change on the namespace
// (or `<order>`) operands; the head reports it on the recorded owner.
changed! {
    partial: "X (*)(L)" => "X (*)(R)";
    default_arg: "int (*)(L)" => "int (*)(R)";
    nested_param: "(*f)(L)" => "(*f)(R)";
    nttp: "(*F)(L)" => "(*F)(R)";
    lambda: "(*f)(L)" => "(*f)(R)";
    tag_attribute: "(*)(L)" => "(*)(R)";
    global_typedef: "(legacy::L)" => "(legacy::R)";
    doubly_nested: "(*)(L)" => "(*)(R)";
    static_assertion: "(*)(L)" => "(*)(R)";
    variable: "(*gv)(L)" => "(*gv)(R)";
    inline_namespace: "(*)(L)" => "(*)(R)";
    friend_spec_nested: "(*)(L)" => "(*)(R)";
    befriending_field: "(*cb)(L)" => "(*cb)(R)";
    befriending_method: "(*f)(L)" => "(*f)(R)";
}

// Main at 0b7c62cdd collides on `legacy::<operands>` for most of these.
split! {
    field, partial, default_arg, nested_param, nttp, lambda, tag_attribute, global_typedef,
    catch_clause, template_arg_type, doubly_nested, class_method, static_assertion, variable,
    inline_namespace, friend_spec_nested, befriending_field, befriending_method, folded_class_field,
}

/// An alias redeclared in the retained dependency part and in the moved
/// part: in the pre image one entity with two declarations, in the post
/// image two entities with one mapped key.
const REDECL_DEP: &str = "namespace legacy { using L = int; using R = int; using F = int (*)(L); }";
const REDECL_PRE: &str = "#include \"dep.h\"\nnamespace legacy { using F = int (*)(R); }\nint one(int) { return 1; }\nint main() { legacy::F f = one; return f(0) != 1; }\n";
const REDECL_POST: &str = "#include \"dep.h\"\nnamespace acme { using F = int (*)(legacy::R); }\nint one(int) { return 1; }\nint main() { acme::F f = one; return f(0) != 1; }\n";

#[test]
fn zz_redeclared_alias_changed_binding_is_seen() {
    let post = REDECL_POST.replace("(legacy::R)", "(legacy::L)");
    let (_, report) = verify_pair("zz327-redecl-changed", REDECL_DEP, REDECL_PRE, &post);
    eprintln!("PROBE redecl-changed: {}", describe(&report));
    assert_ne!(str_at(&report, "verdict"), "verified", "a changed binding verified");
}

#[test]
fn zz_redeclared_alias_unchanged() {
    let (_, report) = verify_pair("zz327-redecl-same", REDECL_DEP, REDECL_PRE, REDECL_POST);
    eprintln!("PROBE redecl-same: {}", describe(&report));
}
