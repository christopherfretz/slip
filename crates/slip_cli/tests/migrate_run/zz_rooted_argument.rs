//! Probes for the rooted text of a macro argument.
use super::wp463_ladders::report;
use super::wp571_split::{LADDERS, migrate_at};
use super::*;

const ENGINE: &[&str] = &["--judged-control"];
const DEP: &str = "#pragma once\nnamespace legacy { int a(); }\n";

/// `ops.def` holds `CALL(pick)` and is read twice. `a` stays and needs
/// `acme::pick`. `b` moves, and a declaration in its body names the same
/// function with a default argument of its own.
fn block_default(standard: &str, options: &[&str]) {
    let a = "#pragma once\n#include \"dep/dep.h\"\nnamespace legacy {
inline int pick(int a, int b = 1) { return a + b; }\n}\nnamespace legacy {
#define CALL(F) inline int b() { int pick(int, int = 5); return F(1); }
#include \"ops.def\"\n#undef CALL\n}\n";
    let main = "#include \"a.h\"\nnamespace legacy {\n#define CALL(F) int a() { return F(1); }
#include \"ops.def\"\n#undef CALL\n}\nint main() { return legacy::a() * 10 + legacy::b(); }\n";
    let extra = [("dep/dep.h", DEP), ("ops.def", "CALL(pick)\n"), ("a.h", a)];
    let tag = format!("zz-block-default-{standard}{}", options.concat());
    // The sources return 26. An image with `CALL(::acme::pick)` returns 22.
    let run = migrate_at(standard, &tag, main, &extra, "", options, None);
    assert_eq!(run.code, 26, "{}", run.patch);
}

#[test]
fn zz_a_default_argument_of_a_block_declaration_keeps_its_value_engine() {
    for standard in ["c++17", "c++20", "c++23"] {
        block_default(standard, ENGINE);
    }
}

#[test]
fn zz_a_default_argument_of_a_block_declaration_keeps_its_value_ladders() {
    for standard in ["c++17", "c++20", "c++23"] {
        block_default(standard, LADDERS);
    }
}

/// The offer is refused, since one use names another class. The counts of the
/// summary should show an offer that was not written, with both options.
#[test]
fn zz_a_refused_rooted_argument_is_counted() {
    let dep = "#pragma once\nnamespace legacy {\nclass Value;\n}\n";
    let a = "#pragma once\n#include \"dep/dep.h\"
#define GET(C, V) V *C::get() { V *p = this; return p; } \\
class Twin { struct Value { char c[7]; }; public: int g() { return sizeof(V); } };
namespace legacy {\nclass Value {\npublic:\n  int v = 3;\n};\n}\n";
    let u = "#pragma once\n#include \"a.h\"\nnamespace legacy {
class User : public Value {\npublic:\n  Value *get();\n};\ninline GET(User, Value)\n}\n";
    let main = "#include \"u.h\"\nint main() { legacy::User u; return u.get()->v + legacy::Twin().g(); }\n";
    let extra = [("dep/dep.h", dep), ("a.h", a), ("u.h", u)];
    for options in [ENGINE, LADDERS] {
        let tag = format!("zz-refused-count{}", options.concat());
        let run = migrate_at("c++20", &tag, main, &extra, "", options, None);
        assert_eq!((run.code, &*run.patch), (10, ""));
        let counts = report(&run.summary).get("rooted_arguments").unwrap();
        let count = |name| get_u64(counts, name).unwrap();
        assert_eq!((count("offered"), count("written")), (1, 0), "{options:?}");
    }
}

/// Another reader passes the argument to a macro that makes a string of it.
/// The rooted text is not offered, as for a `#` that takes it directly.
#[test]
fn zz_an_argument_that_is_passed_on_to_a_string_is_not_offered() {
    let dep = "#pragma once\nnamespace legacy {\nclass Value;\n}\n";
    let a = "#pragma once\n#include \"dep/dep.h\"
#define TEXT(x) #x\n#ifdef LOUD
#define GET(C, V) int unused(); inline int text() { return sizeof(TEXT(V)); }\n#else
#define GET(C, V) V *C::get() { V *p = this; return p; }\n#endif
namespace legacy {\nclass Value {\npublic:\n  int v = 3;\n};\n}\n";
    let u = "#pragma once\n#include \"a.h\"\nnamespace legacy {
class User : public Value {\npublic:\n  Value *get();\n};\ninline GET(User, Value)\n}\n";
    let main = "#include \"u.h\"\nint second();
int main() { legacy::User u; return u.get()->v + second(); }\n";
    let second = "#define LOUD\n#include \"u.h\"\nint second() { return legacy::text(); }\n";
    let extra = [("dep/dep.h", dep), ("a.h", a), ("u.h", u), ("n.cpp", second)];
    let run = migrate_at("c++20", "zz-passed-on", main, &extra, "", ENGINE, None);
    assert_eq!((run.code, &*run.patch), (9, ""));
    let counts = report(&run.summary).get("rooted_arguments").unwrap();
    assert_eq!(get_u64(counts, "offered"), Some(0), "{:?}", run.summary);
}
