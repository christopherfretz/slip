//! A block-scope declaration in a body that an instantiation makes, where the
//! body is not the call operator of the generic lambda itself.
use super::one_image_definition::{
    ENGINE, LADDERS, ORDINARY, Program, STANDARDS, migrate, program,
};
use super::*;

const TWICE: &str = "int probe(int);
int main() { int s = probe(1); s += probe(1); return n == 9 ? 7 : 50 + 0 * s; }\n";
const SECOND: &str = "#include \"dep/dep.h\"\nint probe(int) { n += 1; return 1; }\n";
const BLOCK: &str = "extern __attribute__((const)) int probe(int);";

fn of(name: &'static str, body: &str) -> Program {
    let dep = format!("inline int n = 7;\n{body}\n");
    Program { second: Some(SECOND), ..program(name, &dep, TWICE) }
}

fn not_published(programs: &[Program]) {
    let mut published = vec![];
    for p in programs {
        for (mode, options, _) in [ENGINE, LADDERS, ORDINARY] {
            for standard in STANDARDS {
                let at = format!("zz-{}-{mode}-{standard}", p.name);
                let (root, summary) = migrate(p, &at, standard, options);
                let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
                eprintln!("{at}: {:?} {}", get_str(&summary, "stop_reason"), !patch.is_empty());
                if !patch.is_empty() {
                    published.push(at);
                }
            }
        }
    }
    assert!(published.is_empty(), "published: {published:#?}");
}

fn lambda(name: &'static str, body: &str) -> Program {
    of(
        name,
        &format!(
            "inline constexpr auto l = [](auto) {{ {body} return 1; }};\n\
             template <class T> struct K {{ char c[sizeof(l(T()))]; }};"
        ),
    )
}

#[test]
fn zz_control_direct() {
    not_published(&[lambda("direct", BLOCK)]);
}

#[test]
fn zz_nested_lambda() {
    not_published(&[lambda("nested-lambda", &format!("[] {{ {BLOCK} }}();"))]);
}

#[test]
fn zz_nested_local_class() {
    let body = format!("struct S {{ static auto f() {{ {BLOCK} return 1; }} }}; S::f();");
    not_published(&[lambda("nested-class", &body)]);
}

#[test]
fn zz_nested_generic_lambda() {
    not_published(&[lambda("nested-generic", &format!("[](auto) {{ {BLOCK} }}(1);"))]);
}

#[test]
fn zz_nested_lambda_in_template() {
    let body = format!(
        "template <class U> auto go(U) {{ [] {{ {BLOCK} }}(); return 1; }}\n\
         template <class T> struct K {{ char c[sizeof(go(T()))]; }};"
    );
    not_published(&[of("nested-in-template", &body)]);
}

#[test]
fn zz_variable_template() {
    let body = format!(
        "template <class U> inline const auto v = [] {{ {BLOCK} return 1; }}();\n\
         template <class T> struct K {{ char c[sizeof(v<T>)]; }};"
    );
    not_published(&[of("variable-template", &body)]);
}

#[test]
fn zz_lambda_in_inline_function() {
    let body = format!(
        "inline auto h() {{ return [](auto) {{ {BLOCK} return 1; }}; }}\n\
         template <class T> struct K {{ char c[sizeof(h()(T()))]; }};"
    );
    not_published(&[of("lambda-in-function", &body)]);
}

#[test]
fn zz_lost() {
    let mut p = lambda("lost", BLOCK);
    p.dep = p.dep.replace("namespace acme {", "namespace acme { }\nnamespace legacy {");
    not_published(&[p]);
}

#[test]
fn zz_nested_lambda_weak() {
    let mut p = lambda("nested-lambda-weak", "[] { extern __attribute__((weak)) int probe(int); }();");
    p.second = None;
    p.main = p.main.replace(TWICE, "int probe(int);\nint main() { return &probe ? 7 : 50; }\n");
    not_published(&[p]);
}

#[test]
fn zz_lambda_in_class_in_lambda() {
    let body = format!("struct S {{ static auto f() {{ [] {{ {BLOCK} }}(); return 1; }} }}; S::f();");
    not_published(&[lambda("lambda-class-lambda", &body)]);
}

#[test]
fn zz_nested_lambda_lost() {
    let mut p = lambda("nested-lambda-lost", &format!("[] {{ {BLOCK} }}();"));
    p.dep = p.dep.replace("namespace acme {", "namespace acme { }\nnamespace legacy {");
    not_published(&[p]);
}

#[test]
fn zz_default_argument() {
    let body = format!(
        "template <class U> auto go(U, int = [] {{ {BLOCK} return 1; }}()) {{ return 1; }}\n\
         template <class T> struct K {{ char c[sizeof(go(T()))]; }};"
    );
    not_published(&[of("default-argument", &body)]);
}

#[test]
fn zz_member_initialiser() {
    let body = format!(
        "template <class U> struct R {{ int m = [] {{ {BLOCK} return 1; }}(); }};\n\
         template <class T> struct K {{ char c[sizeof(R<T>{{}})]; }};"
    );
    not_published(&[of("member-initialiser", &body)]);
}

#[test]
fn zz_static_member() {
    let body = format!(
        "template <class U> struct R {{ static inline const auto m = [] {{ {BLOCK} return 1; }}(); }};\n\
         template <class T> struct K {{ char c[sizeof(R<T>::m)]; }};"
    );
    not_published(&[of("static-member", &body)]);
}

/// Each twin has no attribute, or both images have the declaration.
#[test]
fn zz_nested_right_twins() {
    let plain = "[] { extern int probe(int); }();";
    let mut both = lambda("nested-both", &format!("[] {{ {BLOCK} }}();"));
    both.dep.push_str("constexpr int z = sizeof(l(1));\n");
    for p in [lambda("nested-plain", plain), both] {
        for (mode, options, _) in [ENGINE, LADDERS, ORDINARY] {
            let at = format!("zz-{}-{mode}", p.name);
            let (_root, summary) = migrate(&p, &at, "c++20", options);
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{at}");
        }
    }
}
