//! Probe: `requires { typename S<T>; }` where the class template itself is
//! constrained, so naming the specialization is what fails (no nested `type`).
use super::*;

const CASES: &[(&str, &str, &str, bool)] = &[
    (
        "variable",
        "template <class T> constexpr bool dc = requires { typename S<T>; };\n\
         const int r = dc<int>;\nint main() { return r; }\n",
        "dc<int>",
        true,
    ),
    (
        "constructor",
        "template <class T> struct G { G() requires requires { typename S<T>; } {} };\n\
         template <class T> constexpr bool dc = __is_constructible(T);\n\
         const int r = dc<G<int>>;\nint main() { return r; }\n",
        "dc<G<int>>",
        true,
    ),
    (
        "variable-without-value",
        "template <class T> bool dc = requires { typename S<T>; };\n\
         int main() { return dc<int>; }\n",
        "dc<int>",
        false,
    ),
];

#[test]
fn zz_requires_typename_template_id_rejects_value_change() {
    for (name, rest, want, value) in CASES {
        for standard in STANDARDS {
            let tag = format!("zz-typename-{name}-{standard}");
            let work =
                Scratch::from_root(common::work_root, &tag).unwrap().canonicalized().unwrap();
            let text = |cv: &str| {
                format!(
                    "constexpr bool cv = {cv};\n\
                     template <class T> requires (cv) struct S {{}};\n{rest}"
                )
            };
            let (code, stdout, stderr) =
                verify_pair(&work, standard, &text("true"), &text("false"), None);
            assert_compiled_exits(&tag, standard, &work.join("pre"), 1, true);
            assert_compiled_exits(&tag, standard, &work.join("post"), 0, true);
            assert_ne!(code, Some(0), "{tag}: wrong image verified!\n{stdout}\n{stderr}");
            let findings = finding_rows(&stdout);
            assert!(findings.iter().any(|(_, n)| n.contains(want)), "{tag}: {findings:?}");
            assert_eq!(findings.iter().any(|(_, n)| n == "r::<value>"), *value, "{tag}");
        }
    }
}
