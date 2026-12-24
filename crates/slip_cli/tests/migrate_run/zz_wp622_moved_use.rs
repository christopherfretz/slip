//! Probe (WP-622). A read-only header declares a C function in the old root
//! and in a namespace that a moved use looks in next, and the owned definition
//! is in the old root. Before WP-622 the definition moved with its use, and the
//! image was right with GCC and Clang. Now the definition stays, the use still
//! moves without a qualifier, finds the other declaration, and GCC has no
//! constant value and no definition for that one.
use super::wp571_split::migrate_expecting;
use super::wp622_c_linkage::{MODES, gcc_or_none};

/// The call needs a constant value: GCC returns 2 for 1.
const CONSTANT: &str = "#include \"dep/d.h\"\n\
    namespace legacy { extern \"C\" constexpr int w(int a) { return a; } }\n\
    namespace legacy {\n\
    template <class T, int V = w(T{7})> int p(int) { return 1; }\n\
    template <class T> int p(...) { return 2; }\n\
    int g() { return p<int>(0); }\n\
    }\n\
    int main() { return legacy::g(); }\n";
/// The call is in the body of a template: GCC does not link the image.
const BODY: &str = "#include \"dep/d.h\"\n\
    namespace legacy { extern \"C\" inline int w(int a) { return a; } }\n\
    namespace legacy { template <class T> int k(T t) { return w(t); } int g() { return k(1); } }\n\
    int main() { return legacy::g(); }\n";

#[test]
fn zz_wp622_a_moved_use_does_not_find_another_declaration() {
    let mut wrong = Vec::new();
    let constant = "extern \"C\" constexpr int w(int);";
    let inline = "extern \"C\" inline int w(int);";
    for (name, main, first, second) in [
        ("constant-destination", CONSTANT, constant, format!("namespace acme {{ {constant} }}")),
        ("constant-global", CONSTANT, constant, constant.to_owned()),
        ("body-destination", BODY, inline, format!("namespace acme {{ {inline} }}")),
        ("body-global", BODY, inline, inline.to_owned()),
    ] {
        let dep = format!("#pragma once\nnamespace legacy {{ {first} }}\n{second}\n");
        for (mode, options) in MODES {
            let tag = format!("zz-wp622-moved-use-{name}-{mode}");
            let extra = [("dep/d.h", dep.as_str())];
            let run = migrate_expecting(&["-std=c++20"], &tag, main, &extra, "", (options, 0));
            assert_eq!(run.code, 1, "{tag}: {:?}", run.summary);
            if let Some(values) = gcc_or_none(&run, &tag, "-std=c++20", &["m.cpp"])
                && values != [Some(1), Some(1)]
            {
                wrong.push(format!("{tag}: GCC {values:?}\n{}", run.patch));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
