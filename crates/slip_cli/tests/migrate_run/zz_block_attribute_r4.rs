//! More programs of a block-scope declaration with an attribute.

use super::super::wp571_split::migrate_values;
use super::*;

const LAMBDA: &str = "[] { extern void zk() __attribute__((constructor)); return 0; }()";
const SETS_N: &str = "int n = 7;\nnamespace acme { void zk() { n = 50; } }\n";
const RUNS: &str = "int main() { legacy::e(); return n; }\n";
const CALL: &str = "namespace legacy { inline int e() { return f(S(), 0); } }\n";

/// `entity` in `acme`, and `f`, whose return type names `result`.
fn header(entity: &str, result: &str) -> String {
    format!(
        "namespace acme {{ {entity}\ntemplate <class T> auto f(T, long) -> decltype({result}) \
         {{ return 50; }} }}\n"
    )
}

/// Published 50 for 7 in the three modes, with no row, on main too. The
/// declaration is in a lambda that belongs to a class template and to no
/// function of it, or both images instantiate `g`: the one after the move
/// before the definition, the one before the move behind it.
#[test]
fn zz_known_wrong_an_attribute_that_marks_no_function() {
    let class = |member: &str| {
        format!("template <class T> struct K {{ {} }};", member.replace("@L@", LAMBDA))
    };
    let g = "template <class T> inline auto g() { extern void zk() __attribute__((constructor)); return 0; }";
    let once = format!("{SETS_N}{RUNS}");
    let late = format!("{SETS_N}int late() {{ return acme::g<legacy::S>(); }}\n{RUNS}");
    let mut wrong = Vec::new();
    for (name, entity, result, rest, since) in [
        ("member-initializer", class("int v = @L@;"), "K<T>{}.v", &once, 0),
        ("bit-field", class("int a : 1 + @L@;"), "sizeof(K<T>)", &once, 0),
        ("alignas", class("alignas(8 + @L@) int a;"), "sizeof(K<T>)", &once, 0),
        (
            "member-default-argument",
            class("static int r(int = @L@) { return 0; }"),
            "K<T>::r()",
            &once,
            0,
        ),
        ("explicit", class("explicit(@L@) K(T) {}"), "K<T>(T()), 0", &once, 1),
        ("both-images", g.to_owned(), "g<T>()", &late, 0),
    ] {
        let dep = header(&entity, result);
        let main = format!("{CHOSEN}{CALL}{rest}");
        for standard in &STANDARDS[since..] {
            for (mode, options) in ALL_MODES {
                let tag = format!("zz-attribute-{name}-{mode}-{standard}");
                let extra = [("dep/d.h", &dep[..])];
                let (run, values) =
                    migrate_values(standard, &tag, &main, &extra, "", options, None);
                if run.patch.is_empty() || values.map(|value| value.0) != [7, 50] {
                    wrong.push(format!("{tag}: {:?}", run.patch.is_empty()));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Right programs, 7 before and as moved, that no mode publishes and no test
/// names. Main publishes them in the ordinary mode, and the last, `label`, in
/// all three.
#[test]
fn zz_right_programs_that_a_block_scope_declaration_loses() {
    let g = |user: &str| format!("template <class T> inline auto g() {{ {user}; return 0; }}");
    let declares = g("extern void zk() __attribute__((constructor))");
    let befriended = "struct Set { friend void zk(); };";
    for (name, before, entity, rest) in [
        // The definition inherits the attribute, and it changes nothing.
        (
            "no-effect",
            "",
            declares.clone(),
            format!("int n = 7;\nnamespace acme {{ {befriended} void zk() {{}} }}\n{RUNS}"),
        ),
        // The friend comes before `g`: the definition does not inherit it.
        ("friend-first", befriended, declares, format!("{SETS_N}{RUNS}")),
        // The function has the attribute in both images.
        (
            "in-both",
            "void zk() __attribute__((constructor));",
            g("extern void zk()"),
            format!("int n = 1;\nnamespace acme {{ void zk() {{ n = 7; }} }}\n{RUNS}"),
        ),
        // The function has the label in both images.
        (
            "label",
            "int zk() __asm__(\"hook\");",
            g("extern int zk()"),
            format!(
                "namespace acme {{ int zk() {{ return 7; }} }}\nextern \"C\" int hook();\nint main() {{ legacy::e(); return hook(); }}\n"
            ),
        ),
    ] {
        let dep = header(&format!("{before}\n{entity}"), "g<T>()");
        let main = format!("{CHOSEN}{CALL}{rest}");
        for standard in STANDARDS {
            for (mode, options) in ALL_MODES {
                let tag = format!("zz-lost-{name}-{mode}-{standard}");
                let extra = [("dep/d.h", &dep[..])];
                let run = migrate_at(standard, &tag, &main, &extra, "", options, None);
                assert_eq!((run.code, &run.patch[..]), (7, ""), "{tag}");
            }
        }
    }
}
