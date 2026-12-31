//! WP-1055, `spec/landed/migrate/WP-1055.md`: one place of a macro's body that expansions
//! read as two entities. The programs are reduced from real code.
use super::super::emitted_images::gccs;
use super::wp982::{Run, items, published};
use super::*;

/// The overloads of a matcher and the type of each.
const PICK: &str = "#pragma once
namespace acme { struct There {}; }
namespace legacy { namespace m {
inline int pick(int) { return 1; }
inline int pick(long) { return 2; }
using pick_Type0 = int (*)(int);
using pick_Type1 = int (*)(long);
} }\n";
const OVERLOAD: &str = "#include \"m.h\"
#define OV(name, Id) static_cast<::legacy::m::name##_Type##Id>(::legacy::m::name)\n";
/// Its body has the place that is read twice. What it calls is declared by each unit.
const CALLS: &str = "#pragma once
namespace acme { struct There {}; }
#define CALL(name, x) ::legacy::name(x)\n";

/// Runs the program at C++17 with Clang and at gnu++23 with each GCC that is there.
fn ends(run: &Run, check: impl Fn(&Ended, &Compiler, &str)) {
    let gccs = gccs("wp1055").into_iter().map(|gcc| (gcc, "gnu++23"));
    for (compiler, standard) in std::iter::once((clang(), "c++17")).chain(gccs) {
        check(&run.by(&compiler, standard, &ONLY), &compiler, standard);
    }
}

/// Every expansion asks for the same edit. It is made, and the program returns 0 before
/// and after.
fn equal(tag: &str, main: &str, more: &[(&'static str, &str)], edit: &str) {
    let tag = format!("wp1055-{tag}");
    let run = Run { tag: &tag, dep: "", main, policy: "", more };
    ends(&run, |ended, compiler, standard| {
        published(ended, compiler, standard, [0, 0]);
        assert!(ended.ran.patch.contains(edit), "{tag}: {}", ended.ran.patch);
    });
}

/// §1, program a: two overloads.
#[test]
fn wp1055_two_overloads_at_one_place_are_one_edit() {
    let main = "int main() { return OV(pick, 0)(1) + OV(pick, 1)(1L) - 3; }\n";
    let main = format!("{OVERLOAD}{main}");
    equal(
        "overloads",
        &main,
        &[("m.h", PICK)],
        "+#define OV(name, Id) static_cast<::acme::m::name##_Type##Id>(::acme::m::name)\n",
    );
}

/// §1, program b: the name comes through another macro.
#[test]
fn wp1055_two_overloads_through_two_macros_are_one_edit() {
    let main = "#define OV2(name) (OV(name, 0)(1) + OV(name, 1)(1L))
int main() { return OV2(pick) - 3; }\n";
    let main = format!("{OVERLOAD}{main}");
    equal("two-macros", &main, &[("m.h", PICK)], "(::acme::m::name)\n");
}

/// §1, program d.
#[test]
fn wp1055_a_template_and_a_function_at_one_place_are_one_edit() {
    let main = "namespace acme { struct There {}; }
namespace legacy { namespace m {
template <class T> int pick(T *) { return 1; }
inline int pick(int) { return 2; }
} }
#define CALL(name, x) ::legacy::m::name(x)
int main() { char c = 0; return CALL(pick, &c) + CALL(pick, 1) - 3; }\n";
    equal("template", main, &[], "+#define CALL(name, x) ::acme::m::name(x)\n");
}

/// §1, program e.
#[test]
fn wp1055_a_type_and_a_function_at_one_place_are_one_edit() {
    let main = "namespace acme { struct There {}; }
namespace legacy { namespace m {
struct stat { int v; };
inline int stat(int) { return 2; }
} }
#define NAME(key, name) key ::legacy::m::name
int main() { NAME(struct, stat) s{1}; return s.v + NAME(, stat)(1) - 3; }\n";
    equal("type", main, &[], "+#define NAME(key, name) key ::acme::m::name\n");
}

/// §1, program f: two units read the place, each as an entity of its own.
#[test]
fn wp1055_two_units_with_two_entities_at_one_place_are_one_edit() {
    let main = "#include \"c.h\"
namespace legacy { inline int pick(int) { return 0; } }
int main() { return CALL(pick, 1); }\n";
    let other = "#include \"c.h\"
namespace legacy { inline int pick(long) { return 2; } }
int other() { return CALL(pick, 1L); }\n";
    let more = [("c.h", CALLS), ("b.cpp", other)];
    equal("units", main, &more, "+#define CALL(name, x) ::acme::name(x)\n");
}

/// §1: the text is right for one expansion alone. In the image the other calls what the
/// destination has already, and the judge refuses it.
#[test]
fn wp1055_an_expansion_that_resolves_otherwise_is_refused() {
    let dep = "namespace acme { namespace m { inline int pick(char) { return 4; } } }\n";
    let main = "#include \"dep/dep.h\"
namespace legacy { namespace m {
inline int pick(int) { return 1; }
inline int pick(long) { return 2; }
} }
#define CALL(name, x) ::legacy::m::name(x)
int main() { return CALL(pick, 'c') + CALL(pick, 1L) - 3; }\n";
    let run = Run { tag: "wp1055-otherwise", dep, main, policy: "", more: &[] };
    ends(&run, |ended, _, _| {
        let heads = ["proof", "spelling"];
        assert_eq!(items(ended), [["proof", "Changed"], heads, heads], "{}", ended.out);
        assert_eq!(ended.table("refused", "different"), 1, "{}", ended.out);
    });
}
