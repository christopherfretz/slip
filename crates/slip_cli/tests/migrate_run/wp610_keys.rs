//! WP-610. A pass writes the keys of its own input, and the final gate reads
//! those of the original image. Both are built and run, and have to return
//! the same value.
use super::wp438_judge::run_with_standard;
use super::wp463_ladders::rows;
use super::*;

/// The second pass moves `f` and leaves a forwarder, for `foo` finds `f` by
/// the argument that stays. `Key` moved in the first pass and is in the key
/// of `f`. The declaration then lists the forwarder with a key of the first
/// image, a stated limit, so the last gate refuses the image and the run
/// replays the first pass.
pub(super) const KEYED: (&str, [(&str, &str); 3]) = (
    "#include \"defs.h\"
namespace legacy { inline int* h(){return nullptr;} }
namespace sub { namespace acme {}
#include \"shared.h\"
}
namespace legacy { struct Arg {}; }
int foo() { legacy::Arg a; return f(&a); }
int main() { return 0; }
",
    [
        (
            "b.cpp",
            "#include \"defs.h\"
namespace legacy { inline int* h(){return nullptr;} }
namespace sub { namespace acme { int h(); }
#include \"shared.h\"
}
",
        ),
        (
            "defs.h",
            "namespace legacy { struct Key { int v; }; \
             template<class T> int f(T*, Key* k = nullptr){return k ? k->v : 2;} }\n",
        ),
        ("shared.h", "#define FUN ::legacy::f\nstatic int use(){return FUN(legacy::h());}\n"),
    ],
);

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];

/// `h` finds `sub::acme::h` in the second unit only. This pins the macros
/// that take it, so a later pass moves what they name. `Arg` moves in the
/// first pass and is in the key of each of them.
fn reader(shadow: &str, end: &str) -> String {
    format!(
        "#include \"defs.h\"
namespace legacy {{ inline int* h(){{ return nullptr; }} }}
namespace sub {{ namespace acme {{ {shadow} }}
#include \"shared.h\"
}}
{end}"
    )
}

const F: &str = "namespace legacy { struct Arg { int v; }; \
template<class T> int f(T*, Arg* a = nullptr){ return a ? a->v : 5; } }\n";
const USE: &str = "#define FUN ::legacy::f
static int use(){ return FUN(legacy::h()); }\n";
const MAIN: &str = "int other(); int main(){ return sub::use() * 10 + 1 + other(); }\n";
const OTHER: &str = "int other(){ return 1 + sub::use(); }\n";

struct Program {
    defs: String,
    shared: &'static str,
    main: String,
    other: String,
    more: Option<&'static str>,
}

/// Two passes: `h` and `Arg`, then `f`.
fn two() -> Program {
    let (main, other) = (reader("", MAIN), reader("int h();", OTHER));
    Program { defs: F.into(), shared: USE, main, other, more: None }
}

/// The state of each pass and the published patch. The program returns
/// `value` before and after.
fn run(name: &str, standard: &str, program: &Program, value: i32) -> (Vec<String>, String) {
    let root = test_root(&format!("wp610-{name}-{standard}"));
    let Program { defs, shared, main, other, more } = program;
    let mut extra = vec![("defs.h", &**defs), ("shared.h", *shared), ("b.cpp", other)];
    extra.extend(more.map(|text| ("c.cpp", text)));
    let options = ["--site-ladders", "--passes", "4"];
    let summary = run_with_standard(&root, "10", main, "", &extra, &options, standard);
    let units = ["m.cpp", "b.cpp", "c.cpp"].map(|unit| root.join("src").join(unit));
    for image in [false, true] {
        let mut clang = oracle::oracle().link();
        clang.arg(format!("-std={standard}")).args(units.iter().filter(|u| u.exists()));
        if image {
            clang.arg("-ivfsoverlay").arg(root.join("vfs.json"));
        }
        let out = clang.arg("-o").arg(root.join("prog")).output().unwrap();
        assert!(out.status.success(), "{name}: {}", String::from_utf8_lossy(&out.stderr));
        let code = proc::program(root.join("prog")).status().unwrap().code();
        assert_eq!(code, Some(value), "{name} {standard} image {image}");
    }
    let passes = rows(&summary, "passes").iter();
    let states = passes.map(|pass| get_str(pass, "state").unwrap().to_owned()).collect();
    (states, fs::read_to_string(root.join("final.patch")).unwrap())
}

#[test]
fn wp610_a_second_pass_moves_a_function_whose_parameter_moved_in_the_first() {
    for standard in STANDARDS {
        let (states, patch) = run("two", standard, &two(), 57);
        assert_eq!(states, ["banked", "banked", "no_advance"], "{standard}");
        assert!(patch.contains("+#define FUN ::acme::f\n"), "{patch}");
    }
}

/// In the second pass `acme::f` in `three` finds the other `f`, which pins
/// `g`. The key of `g` changes in the first pass and in the third, that of
/// `f` in the first and in the second.
#[test]
fn wp610_a_third_pass_goes_back_to_the_original_keys() {
    let defs = "namespace legacy { struct Arg { int v; }; \
template<class T> T* f(T* p, Arg* a = nullptr){ return a ? nullptr : p; } }
namespace legacy { \
template<class T> int g(T* p, Arg* a = nullptr){ return a ? a->v : p ? 5 : 3; } }\n";
    let shared = "#define FUN ::legacy::f
#define GUN ::legacy::g
static int one(){ return FUN(legacy::h()) == nullptr; }
static int two(){ return GUN(legacy::h()); }
static int three(){ int x = 0; return GUN(legacy::f(&x)); }\n";
    let main = "int other();
int main(){ return sub::one() * 40 + sub::two() * 10 + sub::three() + other(); }\n";
    let other = "int other(){ return sub::one() + sub::two() + sub::three(); }\n";
    let program = Program {
        defs: defs.into(),
        shared,
        main: reader("", main),
        other: reader("int h(); int f(int*);", other),
        more: None,
    };
    for standard in STANDARDS {
        let (states, patch) = run("three", standard, &program, 84);
        assert_eq!(states, ["banked", "banked", "banked", "no_advance"], "{standard}");
        for name in ["#define FUN ::acme::f", "#define GUN ::acme::g"] {
            assert!(patch.contains(&format!("+{name}\n")), "{patch}");
        }
    }
}

/// `loc` stays, and the first pass changes its key. The declaration names it
/// by the original one, or the second pass is abandoned and `f` stays too.
#[test]
fn wp610_a_local_stayer_whose_key_changed_does_not_end_the_passes() {
    let loc = "namespace legacy { namespace { \
template<class T> int loc(T*, Arg* a = nullptr){ return a ? a->v : 5; } } }\n";
    let shared = "#define FUN ::legacy::f
static int use(){ return FUN(legacy::h()); }
static int more(){ int x = 0; return legacy::loc(&x); }\n";
    let program = Program { defs: format!("{F}{loc}"), shared, ..two() };
    for standard in STANDARDS {
        let (states, patch) = run("local", standard, &program, 57);
        assert_eq!(states, ["banked", "banked", "no_advance"], "{standard}");
        assert!(patch.contains("+#define FUN ::acme::f\n"), "{patch}");
    }
}

/// After the first pass `::acme::f` in the macro would call the function
/// that `acme` has, which returns 9. The macro keeps its text.
#[test]
fn wp610_a_name_that_another_entity_has_is_not_written_by_a_later_pass() {
    let program = Program {
        defs: format!("{F}namespace acme {{ inline int f(int*){{ return 9; }} }}\n"),
        ..two()
    };
    for standard in STANDARDS {
        let (states, patch) = run("twin", standard, &program, 57);
        assert!(!states[1..].contains(&"banked".to_owned()), "{states:?}");
        assert!(!patch.contains("+#define FUN"), "{patch}");
    }
}

/// `f` gets the key of a function in a third unit once `Arg` has moved, so
/// both stay where they are.
#[test]
fn wp610_a_key_that_another_unit_has_is_not_taken_by_a_later_pass() {
    let more = "namespace acme { struct Arg { int v; }; \
template<class T> int f(T*, Arg* a = nullptr){ return 9; } }
int c(){ return acme::f((int*)nullptr); }\n";
    let program = Program { more: Some(more), ..two() };
    for standard in STANDARDS {
        let (states, patch) = run("taken", standard, &program, 57);
        assert_eq!(states, ["banked", "no_advance"], "{standard}");
        assert!(!patch.contains("struct Arg") && !patch.contains("+#define FUN"), "{patch}");
    }
}

/// The namespace `acme` is there before `legacy` becomes it, so its key has
/// two originals. Only a name of the namespace itself has no answer then.
#[test]
fn wp610_a_second_pass_moves_into_a_namespace_that_was_there() {
    let program =
        Program { defs: format!("{F}namespace acme {{ struct Z {{ int z; }}; }}\n"), ..two() };
    for standard in STANDARDS {
        let (states, patch) = run("exists", standard, &program, 57);
        assert_eq!(states, ["banked", "banked", "no_advance"], "{standard}");
        assert!(patch.contains("+#define FUN ::acme::f\n"), "{patch}");
    }
}
