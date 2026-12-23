//! Programs whose changed stringized argument a published run does not name,
//! and one whose withdrawn header no run may name.
use super::wp438_judge::run_with_standard;
use super::wp463_ladders::rows;
use super::*;

const API: &str = "#include \"dep/lookup.h\"
#define CHECK(e) check((e), #e)
namespace legacy::detail {
struct S {};
inline int f(S) { return 0; }
}
inline int check(int v, const char *s) { return s[0] == 'd' ? v : v + 5; }
";
const CALL: &str = "CHECK(detail::f(detail::S{}))";

fn named(summary: &Value) -> Vec<(String, String)> {
    rows(get_field(summary, "strings").unwrap(), "listed")
        .iter()
        .map(|row| {
            let file = get_str(row, "file").unwrap();
            (get_str(row, "name").unwrap().to_owned(), file.rsplit('/').next().unwrap().to_owned())
        })
        .collect()
}

fn names(tag: &str, body: &str, files: &[(&str, &str)], expected: &[(&str, &str)]) {
    for standard in ["c++17", "c++20", "c++23"] {
        for (mode, options) in [("ordinary", &[][..]), ("ladders", &["--site-ladders"][..])] {
            let root = test_root(&format!("zz-{tag}-{mode}-{standard}"));
            let source = format!("{API}{body}");
            let summary = run_with_standard(&root, "", &source, "", files, options, standard);
            assert!(!fs::read_to_string(root.join("final.patch")).unwrap().is_empty());
            let expected: Vec<_> =
                expected.iter().map(|(n, f)| ((*n).to_owned(), (*f).to_owned())).collect();
            assert_eq!(named(&summary), expected, "{tag} {mode} {standard}");
        }
    }
}

/// `main()` gives 0 before and 5 after. Its row is `unsupported`,
/// `TypeView/VariableArray`.
#[test]
fn zz_a_function_with_a_variable_length_array_names_its_string() {
    let body = format!("int main() {{ int n = 1; int a[n]; a[0] = 0; return {CALL} + a[0]; }}\n");
    names("vla", &body, &[], &[("main()", "m.cpp")]);
}

/// `main()` gives 0 before and 5 after. The row of `o::h` is
/// `visibility_by_use`.
#[test]
fn zz_a_function_of_a_reopened_namespace_with_visibility_names_its_string() {
    let body = format!(
        "namespace o __attribute__((visibility(\"hidden\"))) {{ int h(int); }}
namespace o {{ int h(int t) {{ return {CALL} + t; }} }}
int main() {{ return o::h(0); }}\n"
    );
    names("visibility", &body, &[], &[("o::h(int)", "m.cpp")]);
}

/// Each file has its own `s()`, and both literals change (0 before, 10
/// after). Both files must be named.
#[test]
fn zz_two_static_functions_of_one_name_are_both_named() {
    let own = format!("static int s() {{ return {CALL}; }}\n");
    let other = format!("{API}{own}int a() {{ return s(); }}\n");
    let body = format!("{own}int a();\nint main() {{ return s() + a(); }}\n");
    names("static", &body, &[("a.cpp", &other)], &[("s()", "a.cpp"), ("s()", "m.cpp")]);
}

/// The first image also changes two strings of `shared.h`, which is then left
/// alone. Only the published string is named.
#[test]
fn zz_the_strings_of_a_withdrawn_header_are_not_named() {
    let h = "#pragma once\nnamespace legacy { template <class T> struct V { int get(); \
             int k() { return 2; } }; }\n#include \"dep/impl.h\"\n";
    let dep =
        "#pragma once\nnamespace legacy { template <class T> int V<T>::get() { return 1; } }\n";
    let shared = "namespace legacy { int shared(); inline int own() { return 0; } }
#define SHARED(e) shared_check((e), #e)
inline int shared_check(int v, const char *) { return v; }
inline int first() { return SHARED(legacy::own()); }
inline int second() { return SHARED(legacy::own()); }
";
    let unit = "#include \"h.h\"
int f() { legacy::V<int> v; return v.get() + v.k(); }
#include \"shared.h\"
";
    let source = "#include \"shared.h\"
namespace legacy { struct T {}; inline int t(T) { return 0; } }
#define TEXT(e) keep((e), #e)
inline int keep(int v, const char *) { return v; }
int text() { return TEXT(legacy::t(legacy::T{})); }
";
    for limit in ["0", ""] {
        let root = test_root(&format!("zz-withdrawn-{}", limit.len()));
        let files = [("h.h", h), ("dep/impl.h", dep), ("shared.h", shared), ("u.cpp", unit)];
        let summary = run_with_standard(&root, limit, source, "", &files, &[], "c++20");
        assert_eq!(named(&summary), [("text()".to_owned(), "m.cpp".to_owned())], "{limit}");
    }
}
