//! A lost candidate completes `K<int>`, whose friend redeclares a function
//! with something that its other declarations do not say (`spec/verify.md` §4
//! step 3 "Added by an instantiation in one image only", WP-696). No mode
//! publishes the image: the function's own unit changes, a direct finding. The
//! standards are C++17, C++20 and C++23.
use super::one_image_definition::{
    ENGINE, LADDERS, ORDINARY, Program, STANDARDS, compilers, migrate, program, right,
    verify_report,
};
use super::wp571_split::migrate_at;
use super::wp584_compilers::published;
use super::*;
use crate::built::{gcc, with_linker};

/// What Clang 19 and what each GCC gives for an image: a value, or no
/// program.
type Values = [Option<i32>; 2];
const SEVEN: Values = [Some(7), Some(7)];

/// The value of `main` with each compiler, `None` where it does not compile.
fn run_each(root: &Path, standard: &str, main: &Path) -> Vec<Option<i32>> {
    let value = |mut compiler: std::process::Command| {
        compiler.arg(format!("-std={standard}")).args(["-O1", "-w", "-I"]).arg(root.join("src"));
        let out = compiler.arg(main).arg("-o").arg(root.join("prog")).output().unwrap();
        out.status.success().then(|| proc::program(root.join("prog")).status().unwrap().code())?
    };
    compilers().into_iter().map(value).collect()
}

/// `p` gives 7 before the move and `after` after it. `entity` is the function
/// the friend redeclares. `ladders` and `ordinary` are the stops of these
/// modes, `None` where the mode publishes the image.
fn refused(
    p: &Program,
    entity: &str,
    after: Values,
    [ladders, ordinary]: [Option<&'static str>; 2],
) {
    let modes = [
        (ENGINE.0, ENGINE.1, Some(ENGINE.2)),
        (LADDERS.0, LADDERS.1, ladders),
        (ORDINARY.0, ORDINARY.1, ordinary),
    ];
    for (mode, options, stop) in modes {
        for standard in STANDARDS {
            let at = format!("one-image-{}-{mode}-{standard}", p.name);
            let (root, summary) = migrate(p, &at, standard, options);
            let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
            let image = if let Some(stop) = stop {
                assert_eq!(get_str(&summary, "stop_reason"), Some(stop), "{at}");
                assert!(patch.is_empty(), "{at}: {patch}");
                let moved = root.join("moved.cpp");
                fs::write(&moved, p.main.replace("legacy", "acme")).unwrap();
                moved
            } else {
                assert!(!patch.is_empty(), "{at}");
                let image = published(&root);
                let report = verify_report(&at, &root, &image);
                assert_eq!(get_str(&report, "verdict"), Some("not_verified"), "{at}");
                let findings = get_field(&report, "findings").unwrap();
                let Some(Value::Array(groups)) = get_field(findings, "groups") else {
                    panic!("{at}: {findings:?}")
                };
                let named = |g: &Value| get_str(g, "name") == Some(entity);
                assert!(groups.iter().any(named), "{at}: {groups:?}");
                image
            };
            for (main, [clang, gcc]) in [(root.join("src/m.cpp"), SEVEN), (image, after)] {
                let values = run_each(&root, standard, &main);
                assert_eq!(values[0], clang, "{at}: Clang");
                assert!(values[1..].iter().all(|&value| value == gcc), "{at}: {values:?}");
            }
        }
    }
}

/// The publication gate rejects the direct finding and withdraws the edits.
fn wrong(p: &Program, entity: &str, after: Values) {
    refused(p, entity, after, [Some("base_verified"); 2]);
}

const CONSTRUCTOR: &str = "inline int n = 7;
int probe();
template <class T> struct K { friend __attribute__((constructor)) int probe(); };\n";
/// `probe` counts its calls, and `const` lets a compiler drop one of two.
const PURE: &str = "inline int n = 7;
int probe(int);
template <class T> struct K { friend __attribute__((const)) int probe(int); };\n";
const COUNTED: &str = "__attribute__((noinline)) int probe(int) { n += 1; __asm__ volatile(\"\"); \
return 1; }
int main() { int s = probe(1); s += probe(1); return n == 9 ? 7 : 50 + 0 * s; }\n";
const STARTED: &str = "int probe() { n = 50; return 1; }\nint main() { return n; }\n";
const MAIN: &str = "int main() { return 7; }\n";

#[test]
fn an_attribute_that_the_move_adds_is_not_published() {
    let p = program("added-constructor", CONSTRUCTOR, STARTED);
    wrong(&p, "probe()", [Some(7), Some(50)]);
    let p = program("added-const", PURE, COUNTED);
    wrong(&p, "probe(int)", [Some(7), Some(50)]);
}

/// A friend with a default argument has to be the only declaration of the
/// function ([dcl.fct.default]/4), so the image after the move is ill-formed.
/// The front end accepts it (Kiln WP-5769). This finding does not depend on
/// that: when the front end diagnoses the friend, the image is refused for
/// its `diagnostic` first, and the stop reasons here change.
#[test]
fn a_default_argument_that_the_move_adds_is_not_published() {
    let template = "template <class U> int probe(U, int);
template <class T> struct K { template <class U> friend int probe(U, int = 1) { return 1; } };\n";
    wrong(&program("added-default-template", template, MAIN), "probe", [None, None]);
    // Clang 19 accepts this one.
    let function = "int probe(int, int);
template <class T> struct K { friend int probe(T, int = 1) { return 1; } };\n";
    wrong(&program("added-default", function, MAIN), "probe(int, int)", [Some(7), None]);
}

#[test]
fn right_programs_whose_friend_adds_nothing_are_published() {
    let plain = CONSTRUCTOR.replace("friend __attribute__((constructor))", "friend");
    let again =
        CONSTRUCTOR.replace("\nint probe();", "\n__attribute__((constructor)) int probe();");
    let pure = PURE.replace("\nint probe", "\n__attribute__((const)) int probe");
    right(&[
        // The calls that `const` drops are dropped before the move too.
        program("adds-const-again", &pure, &COUNTED.replace("n == 9", "n == 7")),
        program("adds-nothing", &plain, STARTED),
        program("adds-again", &again, &STARTED.replace("return n;", "return n - 43;")),
    ]);
}

/// A known loss, before WP-696 too: the unit of a member of an instantiated
/// class reads every declaration of its chain, and the friend that completing
/// `K<int>` makes is one more. The ordinary mode publishes the right image.
#[test]
fn a_friend_that_is_a_member_of_an_instantiation_is_refused() {
    for (name, attribute) in [("member-plain", ""), ("member-cold", "__attribute__((cold))")] {
        let dep = format!(
            "template <class T> struct S {{ int f(); }};
template <class T> int S<T>::f() {{ return 7; }}
template <class T> struct K {{ friend {attribute} int S<T>::f(); }};\n"
        );
        let p = program(name, &dep, "int main() { return S<int>().f(); }\n");
        refused(&p, "S<int>::f()", SEVEN, [Some(LADDERS.2), None]);
    }
}

/// Two readers select different overloads by one macro text, so it is one
/// proposal and each reader's selection is the right one (WP-610). In the
/// second reader the text tries a candidate that completes `K<int>`. What the
/// friend does to `probe` there is a finding on another unit than the call,
/// and it refuses the text for both readers. A friend that adds nothing does
/// not.
#[test]
fn equal_texts_do_not_admit_what_an_instantiation_changes() {
    let header = "#pragma once
namespace legacy { namespace detail {
inline int take(int) { return 3; }
inline int take(long) { return 4; }
} }
#define TAKE(E) legacy::detail::take(E)\n";
    let main = "#include \"t.h\"\nint other();\nint main() { return TAKE(1) + other(); }\n";
    let candidate = "namespace acme { namespace detail { int take(const K<int> &); } }\n";
    let constructor = "__attribute__((constructor)) int probe();";
    let weak = "extern \"C\" __attribute__((weak)) int probe();";
    let started = "int probe() { n = 50; return 1; }\nint other() { return TAKE(1L) + n - 7; }\n";
    let asks = "int other() { int (*volatile p)() = probe; return TAKE(1L) + (p ? 43 : 0); }\n";
    for (name, first, friend, unit, after) in [
        ("adds", "int probe();", constructor, started, Some(50)),
        ("defines", weak, "int probe() { return 1; }", asks, Some(50)),
        ("nothing", "int probe();", "int probe();", started, None),
    ] {
        let dep = format!(
            "#pragma once\ninline int n = 7;\n{first}\n\
             template <class T> struct K {{ K(T); friend {friend} }};\n{candidate}"
        );
        let unit = format!("#include \"dep/d.h\"\n#include \"t.h\"\n{unit}");
        let extra = [("dep/d.h", &*dep), ("t.h", header), ("b.cpp", &unit)];
        for standard in STANDARDS {
            for (mode, options) in [(ENGINE.0, ENGINE.1), (LADDERS.0, LADDERS.1)] {
                let at = format!("one-text-{name}-{mode}-{standard}");
                let run = migrate_at(standard, &at, main, &extra, "", options, None);
                assert_eq!(run.code, 7, "{at}");
                let rewritten = run.patch.contains("+#define TAKE(E) ::acme::detail::take(E)");
                assert_eq!(rewritten, after.is_none(), "{at}: {}\n{:?}", run.patch, run.summary);
                if mode == ENGINE.0 {
                    let stop = if after.is_none() { "refusal_free" } else { "rejected" };
                    assert_eq!(run.stop(), stop, "{at}: {:?}", run.summary);
                }
                // What the refused text gives.
                let Some(after) = after else { continue };
                let moved = run.root.join("moved");
                fs::create_dir_all(moved.join("dep")).unwrap();
                let file = |name: &str, text: &str| {
                    fs::write(moved.join(name), text.replace("legacy", "acme")).unwrap();
                };
                file("m.cpp", main);
                for (name, text) in extra {
                    file(name, text);
                }
                let Some(gcc) = gcc("one text for two readers") else { continue };
                let mut build = with_linker(&gcc);
                build.arg(format!("-std={standard}")).args(["-w", "-I"]).arg(&moved);
                let units = ["m.cpp", "b.cpp"].map(|unit| moved.join(unit));
                let out = build.args(units).arg("-o").arg(moved.join("prog")).output().unwrap();
                assert!(out.status.success(), "{at}: {}", String::from_utf8_lossy(&out.stderr));
                let code = proc::program(moved.join("prog")).status().unwrap().code();
                assert_eq!(code, Some(after), "{at}");
            }
        }
    }
}
