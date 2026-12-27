//! WP-610. A pass writes the keys of its own input, and the final gate reads
//! those of the original image. Both are built and run, and have to return
//! the same value.
use super::wp438_judge::run_with_standard;
use super::wp463_ladders::rows;
use super::*;
use std::collections::{BTreeMap, BTreeSet};

/// The second pass moves `f` and leaves a forwarder, for `foo` finds `f` by
/// the argument that stays. `Key` moved in the first pass and is in the key
/// of `f`. The declaration then lists the forwarder with a key of the first
/// image, a stated limit, so the last gate refuses the image and the run
/// replays the first pass.
pub(super) const KEYED: (&str, [(&str, &str); 3]) = (
    "#include \"defs.h\"
namespace legacy { inline int* h(){return nullptr;} }
namespace legacy { inline int* k(int){return nullptr;} }
namespace sub { namespace acme { struct Z; int k(Z); int k(Z, Z); }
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
namespace legacy { inline int* k(int){return nullptr;} }
namespace sub { namespace acme { int h(); int k(int); }
#include \"shared.h\"
}
",
        ),
        (
            "defs.h",
            "namespace legacy { struct Key { int v; }; \
             template<class T> int f(T*, Key* k = nullptr){return k ? k->v : 2;} }\n",
        ),
        ("shared.h", TWICE),
    ],
);

/// The macro takes two calls that are written anew. `acme::h` and `acme::k`
/// name something else in the second unit, whose errors are at the macro.
/// The first unit gives no error for `k` before `h` is right. So two
/// judgments in turn blame the macro, which is pinned, and what it names
/// moves in the next pass.
pub(super) const TWICE: &str = "#define FUN ::legacy::f
static int use(){ auto a = FUN(legacy::h()); return FUN(legacy::k(a)); }\n";

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];

/// The readers of [`TWICE`]. `Arg` moves in the first pass and is in the key
/// of each function that a macro names.
pub(super) fn reader(shadow: &str, end: &str) -> String {
    format!(
        "#include \"defs.h\"
namespace legacy {{ inline int* h(){{ return nullptr; }} }}
namespace legacy {{ template<class T> int* k(T){{ return nullptr; }} }}
namespace sub {{ namespace acme {{ {shadow} }}
#include \"shared.h\"
}}
{end}"
    )
}

const F: &str = "namespace legacy { struct Arg { int v; }; \
template<class T> int f(T*, Arg* a = nullptr){ return a ? a->v : 5; } }\n";
/// What `acme` has in the first unit and in the second.
pub(super) const FIRST: &str = "struct Z; int k(Z); int k(Z, Z);";
pub(super) const SECOND: &str = "int h(); int k(int);";
const MAIN: &str = "int other(); int main(){ return sub::use() * 10 + 1 + other(); }\n";
const OTHER: &str = "int other(){ return 1 + sub::use(); }\n";

struct Program {
    defs: String,
    shared: String,
    main: String,
    other: String,
    more: Option<&'static str>,
    policy: &'static str,
}

/// Two passes: `h`, `k` and `Arg`, then `f`.
fn two() -> Program {
    let (main, other) = (reader(FIRST, MAIN), reader(SECOND, OTHER));
    Program { defs: F.into(), shared: TWICE.into(), main, other, more: None, policy: "" }
}

/// The state of each pass and the published patch. The program returns
/// `value` before and after.
fn run(name: &str, standard: &str, program: &Program, value: i32) -> (Vec<String>, String) {
    let (summary, patch) = run_passes(name, standard, program, value, &["4"]);
    let passes = rows(&summary, "passes").iter();
    (passes.map(|pass| get_str(pass, "state").unwrap().to_owned()).collect(), patch)
}

fn run_passes(
    name: &str,
    standard: &str,
    program: &Program,
    value: i32,
    passes: &[&str],
) -> (Value, String) {
    let root = test_root(&format!("wp610-{name}-{standard}"));
    let Program { defs, shared, main, other, more, policy } = program;
    let mut extra = vec![("defs.h", &**defs), ("shared.h", &**shared), ("b.cpp", other)];
    extra.extend(more.map(|text| ("c.cpp", text)));
    let options = [&["--site-ladders", "--passes"], passes].concat();
    let summary = run_with_standard(&root, "10", main, policy, &extra, &options, standard);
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
    // A unit that a later pass moved is counted by its key in the sources.
    let census = summary.get("stayer_census").unwrap();
    assert_eq!(get_u64(census, "unexplained"), Some(0), "{name} {standard} {census:?}");
    (summary, fs::read_to_string(root.join("final.patch")).unwrap())
}

#[test]
fn wp610_a_second_pass_moves_a_function_whose_parameter_moved_in_the_first() {
    for standard in STANDARDS {
        let (states, patch) = run("two", standard, &two(), 57);
        assert_eq!(states, ["banked", "banked", "no_advance"], "{standard}");
        assert!(patch.contains("+#define FUN ::acme::f\n"), "{patch}");
    }
}

/// The macros of `f` and `e`, which the first pass pins. The second moves
/// both and pins `G`, whose calls take them.
pub(super) fn chain(names: &[(&str, &str)]) -> String {
    let early = [("FUN", "f"), ("FAN", "e")].map(|(name, of)| {
        format!(
            "#define {name} ::legacy::{of}
static int* use_{of}(){{ auto a = {name}(legacy::h()); return {name}(legacy::k(a)); }}\n"
        )
    });
    let late = names.iter().map(|(name, of)| {
        format!(
            "#define {name} ::legacy::{of}
static int one_{of}(){{ auto a = {name}(legacy::h()); return {name}(legacy::k(a)); }}
static int two_{of}(){{ int x = 0; auto b = {name}(legacy::f(&x)); \
             return {name}(legacy::e(b ? nullptr : &x)); }}\n"
        )
    });
    early.into_iter().chain(late).collect()
}

fn three(shared: String, functions: &str, [main, other]: [&str; 2]) -> Program {
    let defs = format!(
        "namespace legacy {{ struct Arg {{ int v; }}; }}
namespace legacy {{ template<class T> int* f(T*, Arg* a = nullptr){{ return nullptr; }} }}
namespace legacy {{ template<class T> int* e(T*, Arg* a = nullptr){{ return nullptr; }} }}
{functions}"
    );
    let main = reader("struct Z; int k(Z); int k(Z, Z); int e(Z); int e(Z, Z);", main);
    let other = reader("int h(); int k(...); int f(...); int e(...);", other);
    Program { defs, shared, main, other, more: None, policy: "" }
}

/// The key of `g` changes in the first pass and in the third, that of `f` in
/// the first and in the second.
#[test]
fn wp610_a_third_pass_goes_back_to_the_original_keys() {
    let g = "namespace legacy { \
template<class T> int g(T* p, Arg* a = nullptr){ return a ? a->v : p ? 5 : 3; } }\n";
    let main = "int other();
int main(){ return sub::one_g() * 10 + sub::two_g() + other(); }\n";
    let other =
        "int other(){ return sub::one_g() + sub::two_g() + (sub::use_f() || sub::use_e()); }\n";
    let program = three(chain(&[("GUN", "g")]), g, [main, other]);
    for standard in STANDARDS {
        let (states, patch) = run("three", standard, &program, 39);
        assert_eq!(states, ["banked", "banked", "banked", "no_advance"], "{standard}");
        for name in ["#define FUN ::acme::f", "#define GUN ::acme::g"] {
            assert!(patch.contains(&format!("+{name}\n")), "{patch}");
        }
    }
}

/// The macro writes the namespace and its argument the name.
#[test]
fn wp610_a_second_pass_moves_a_name_from_a_macro_argument() {
    let shared = "#define FUN(n) ::legacy::n
static int use(){ auto a = FUN(f)(legacy::h()); return FUN(f)(legacy::k(a)); }\n";
    for standard in STANDARDS {
        let (states, patch) =
            run("argument", standard, &Program { shared: shared.into(), ..two() }, 57);
        assert_eq!(states, ["banked", "banked", "no_advance"], "{standard}");
        assert!(patch.contains("+#define FUN(n) ::acme::n\n"), "{patch}");
    }
}

/// The reported movers, and the name and rule of each stayer by its key.
fn sides(summary: &Value) -> (BTreeSet<&str>, BTreeMap<&str, (&str, &str)>) {
    let movers = rows(summary.get("sides").unwrap(), "movers");
    let movers: BTreeSet<_> = movers.iter().map(|key| key.as_str().unwrap()).collect();
    let census = summary.get("stayer_census").unwrap();
    let field = |row, name| get_str(row, name).unwrap();
    let stayers: BTreeMap<_, _> = rows(census, "rows")
        .iter()
        .map(|row| (field(row, "key"), (field(row, "name"), field(row, "rule"))))
        .collect();
    assert_eq!(get_u64(census, "movers"), Some(movers.len() as u64));
    assert_eq!(get_u64(census, "stayers"), Some(stayers.len() as u64));
    (movers, stayers)
}

/// A run with one pass gives the keys in the sources. `f` moves in the second
/// pass, whose input has another key for it.
#[test]
fn wp610_the_summary_counts_a_mover_of_a_later_pass_by_its_original_key() {
    for standard in STANDARDS {
        let (one, _) = run_passes("one-pass", standard, &two(), 57, &["1"]);
        let (first, stayers) = sides(&one);
        assert_eq!(first.len(), 3, "{first:?}");
        let names: Vec<_> = stayers.values().map(|(name, _)| *name).collect();
        assert_eq!(names, ["legacy::f"], "{standard}");
        let (both, patch) = run_passes("two-passes", standard, &two(), 57, &["4"]);
        let (movers, left) = sides(&both);
        assert!(left.is_empty(), "{standard} {left:?}");
        assert_eq!(movers, &first | &stayers.keys().copied().collect(), "{standard}");
        assert!(patch.contains("+#define FUN ::acme::f\n"), "{patch}");
    }
}

/// The key of `g` changes in the first pass. Only `f` moves in the second,
/// for `::acme::g` in the macro would call the function that `acme` has.
#[test]
fn wp610_the_summary_keeps_the_rule_of_a_stayer_whose_key_changed() {
    let shared = "#define FUN ::legacy::f
#define GUN ::legacy::g
static int two(){ return GUN(legacy::h()); }
static int use(){ auto a = FUN(legacy::h()); return FUN(legacy::k(a)) + two() - 3; }\n";
    let alone = "--no-old-spelling-aliases";
    let defs = format!(
        "{F}namespace legacy {{ template<class T> int g(T*, Arg* a = nullptr){{ return 3; }} }}
namespace acme {{ inline int g(int*){{ return 9; }} }}\n"
    );
    let program = Program { defs, shared: shared.into(), ..two() };
    for standard in STANDARDS {
        let (one, _) = run_passes("one-stays", standard, &program, 57, &["1", alone]);
        let (_, before) = sides(&one);
        let (all, patch) = run_passes("g-stays", standard, &program, 57, &["4", alone]);
        let (movers, stayers) = sides(&all);
        assert!(patch.contains("+#define FUN ::acme::f\n"), "{patch}");
        assert!(!patch.contains("+#define GUN"), "{patch}");
        assert_eq!(movers.len(), 4, "{standard} {movers:?}");
        let [(key, row)] = stayers.iter().collect::<Vec<_>>()[..] else { panic!("{stayers:?}") };
        assert_eq!(*row, ("legacy::g", "S6:pin"), "{standard}");
        assert_eq!(before.get(key), Some(row), "{standard} {before:?}");
    }
}

/// The third pass moves `g` and `one`, whose keys the first one changed. The
/// call in `foo` needs `g` where it was, so the last gate refuses the image
/// and the run undoes the move of `g` alone.
#[test]
fn wp610_a_replay_keeps_a_mover_beside_the_one_it_undoes() {
    let functions =
        "namespace legacy { template<class T> int g(T*, Arg* a = nullptr){ return 2; } }
namespace legacy { template<class T> int one(T*, Arg* a = nullptr){ return 3; } }\n";
    let main = "namespace legacy { struct Own {}; }
int foo(){ legacy::Own a; return g(&a); }
int main(){ return foo() * 10 + sub::two_one(); }\n";
    let shared = chain(&[("GUN", "g"), ("ONE", "one")]);
    let program = Program { policy: "stay legacy::Own\n", ..three(shared, functions, [main, ""]) };
    let alone = "--no-old-spelling-aliases";
    for standard in STANDARDS {
        let (summary, patch) = run_passes("beside", standard, &program, 23, &["4", alone]);
        let field = |name, key| -> Vec<_> {
            rows(&summary, name).iter().map(|row| get_str(row, key).unwrap()).collect()
        };
        assert_eq!(field("passes", "state"), ["banked", "banked", "banked", "no_advance"]);
        assert_eq!(field("replays", "action"), ["step_back", "step_back"], "{standard}");
        assert!(patch.contains("+#define ONE ::acme::one\n"), "{patch}");
        assert!(!patch.contains("+#define GUN"), "{patch}");
        let (movers, stayers) = sides(&summary);
        assert_eq!(movers.len(), 6, "{standard} {movers:?}");
        let names: BTreeSet<_> = stayers.into_values().collect();
        let expected = [("legacy::Own", "S3:policy"), ("legacy::g", "S6:pin")];
        assert_eq!(names, BTreeSet::from(expected), "{standard}");
    }
}

/// An entity that is local to a file is known by its key and the file.
#[test]
fn wp610_a_static_function_of_a_later_pass_is_a_mover() {
    let program = Program { defs: F.replace("int f(", "static int f("), ..two() };
    for standard in STANDARDS {
        let (summary, patch) = run_passes("static", standard, &program, 57, &["3"]);
        assert!(patch.contains("+#define FUN ::acme::f\n"), "{patch}");
        let (movers, stayers) = sides(&summary);
        assert_eq!(stayers, BTreeMap::new(), "{standard}");
        assert_eq!(movers.len(), 4, "{standard} {movers:?}");
    }
}

/// The call of `pick` in its own body finds no spelling, so each pass keeps
/// `pick` with a wrap that a judgment tries out. No plan holds that pin. `Par`
/// moves in the first pass and is in the key of `pick`, which the second pass
/// declares.
#[test]
fn wp610_a_function_that_a_later_pass_wraps_is_declared_by_its_original_key() {
    let pick = "namespace missing {}
namespace legacy {
template<class T> int pick(T t, ::legacy::Par* a = nullptr) {
#define acme missing
return t ? legacy::pick(t-1) : 0;
#undef acme
}
}
int other(); int main(){ return sub::use() * 10 + 1 + other() + legacy::pick(2); }\n";
    let defs = format!("{F}namespace legacy {{ struct Par {{ int v; }}; }}\n");
    let program = Program { defs, main: reader(FIRST, pick), ..two() };
    for standard in STANDARDS {
        let (summary, patch) = run_passes("wrapped", standard, &program, 57, &["2"]);
        let states: Vec<_> =
            rows(&summary, "passes").iter().filter_map(|p| get_str(p, "state")).collect();
        assert_eq!(states, ["banked", "banked"], "{standard}");
        assert!(patch.contains("+#define FUN ::acme::f\n"), "{patch}");
        let (movers, stayers) = sides(&summary);
        assert_eq!(movers.len(), 5, "{standard} {movers:?}");
        let names: Vec<_> = stayers.into_values().collect();
        assert_eq!(names, [("legacy::pick", "S6:pin")], "{standard}");
    }
}

const LOC: &str = "namespace legacy { namespace { \
template<class T> int loc(T*, Arg* a = nullptr){ return a ? a->v : 5; } } }\n";

/// Three passes with [`LOC`], a call of it, and `more` beside it.
fn with_local(name: &str, standard: &str, more: &str) -> (Value, String) {
    let shared = format!("{TWICE}static int more(){{ int x = 0; return legacy::loc(&x); }}\n");
    let program = Program { defs: format!("{F}{LOC}{more}"), shared, ..two() };
    let (summary, patch) = run_passes(name, standard, &program, 57, &["3"]);
    let states: Vec<_> =
        rows(&summary, "passes").iter().map(|p| get_str(p, "state").unwrap()).collect();
    assert_eq!(states, ["banked", "banked", "no_advance"], "{standard}");
    assert!(patch.contains("+#define FUN ::acme::f\n"), "{patch}");
    (summary, patch)
}

/// `loc` stays, for `acme` has a function that the new name would call. The
/// first pass changes the key of `loc`. The declaration names it by the
/// original one, or the second pass is abandoned and `f` stays too.
#[test]
fn wp610_a_local_stayer_whose_key_changed_does_not_end_the_passes() {
    let namesake = "namespace acme { inline int loc(int*){ return 9; } }\n";
    for standard in STANDARDS {
        let (summary, patch) = with_local("local", standard, namesake);
        // The type of its parameter moved, which is in its key.
        assert!(patch.contains("int loc(T*, ::acme::Arg* a = nullptr)"), "{patch}");
        let (movers, stayers) = sides(&summary);
        assert_eq!(movers.len(), 4, "{standard} {movers:?}");
        let names: Vec<_> = stayers.into_values().collect();
        assert_eq!(names, [("legacy::(anonymous namespace)::loc", "S6:pin")], "{standard}");
    }
}

/// Without that function `loc` moves too. The call stands beside `sub::acme`,
/// so its name begins with `::` (WP-858).
#[test]
fn wp858_a_local_function_moves_beside_a_namespace_of_the_new_name() {
    for standard in STANDARDS {
        let (summary, patch) = with_local("local-moves", standard, "");
        assert!(patch.contains("return ::acme::loc(&x);"), "{patch}");
        let (movers, stayers) = sides(&summary);
        assert_eq!(stayers, BTreeMap::new(), "{standard}");
        assert_eq!(movers.len(), 5, "{standard} {movers:?}");
    }
}

/// A policy line with a key names an entity of the sources. The first pass
/// changes the key of `f`, so the second has no entity for the line. It is
/// abandoned, and nothing moves against the policy.
#[test]
fn wp610_limit_a_policy_by_key_ends_the_passes_when_the_key_changes() {
    const KEY: &str = "d390d5bb6737ca6acb3ef37e16b49dcf9d8732a0e025e9c640549c7bdebea113";
    let by_key = "stay @d390d5bb6737ca6acb3ef37e16b49dcf9d8732a0e025e9c640549c7bdebea113\n";
    for standard in STANDARDS {
        for (policy, state) in [(by_key, "abandoned"), ("stay legacy::f\n", "no_advance")] {
            let program = Program { policy, ..two() };
            let (summary, patch) = run_passes("policy", standard, &program, 57, &["3"]);
            let [first, second] = rows(&summary, "passes") else { panic!("{summary:?}") };
            let states = [first, second].map(|p| get_str(p, "state").unwrap());
            assert_eq!(states, ["banked", state], "{standard}");
            let cause = get_str(second, "cause").unwrap_or_default();
            assert_eq!(cause == "policy_names_nothing", state == "abandoned", "{cause}");
            assert!(patch.contains("namespace legacy { template<class T> int f("), "{patch}");
            let (movers, stayers) = sides(&summary);
            assert_eq!(movers.len(), 3, "{standard} {movers:?}");
            assert_eq!(stayers, BTreeMap::from([(KEY, ("legacy::f", "S3:policy"))]), "{standard}");
        }
    }
}

/// The forwarder of `pick` that the first pass writes is a declaration in
/// the input of the second. It is no unit of the sources.
#[test]
fn wp610_the_summary_leaves_out_what_the_run_declared() {
    for standard in STANDARDS {
        let (summary, patch) = run_passes("forwarder", standard, &forwards(""), 57, &["3"]);
        assert!(patch.contains("using ::acme::pick;"), "{patch}");
        let states: Vec<_> = rows(&summary, "passes").iter().map(|p| get_str(p, "state")).collect();
        assert_eq!(states[..2], [Some("banked"); 2], "{standard}");
        let (movers, stayers) = sides(&summary);
        assert!(stayers.is_empty(), "{standard} {stayers:?}");
        assert_eq!(movers.len(), 4, "{standard} {movers:?}");
    }
}

/// The first pass leaves a forwarder of `pick` and the second moves `f`.
fn forwards(before: &str) -> Program {
    let defs = format!(
        "{before}namespace legacy {{ inline int pick(int){{ return 1; }} }}
namespace legacy {{ template<class T> int f(T* x){{ return x ? pick(*x) : 5; }} }}\n"
    );
    Program { defs, ..two() }
}

/// A forwarder that the sources have is one of their units.
#[test]
fn wp610_the_summary_counts_a_forwarder_of_the_sources() {
    let old = "namespace acme { inline int old(int){ return 6; } }
namespace legacy { using ::acme::old; }\n";
    let program = Program { policy: "stay legacy::old\n", ..forwards(old) };
    for standard in STANDARDS {
        let options = ["3", "--no-old-spelling-aliases"];
        let (summary, patch) = run_passes("theirs", standard, &program, 57, &options);
        assert!(patch.contains("using ::acme::pick;"), "{patch}");
        let (movers, stayers) = sides(&summary);
        assert_eq!(movers.len(), 4, "{standard} {movers:?}");
        let rows: Vec<_> = stayers.into_values().collect();
        assert_eq!(rows, [("legacy::old", "S3:policy")], "{standard}");
    }
}

/// `legacy::pick` in the third unit names another function than the forwarder
/// that the first pass writes, and both have one key.
#[test]
fn wp610_the_summary_counts_a_forwarder_with_the_key_of_a_declared_one() {
    const KEY: &str = "436e2029975623034b50f2348d71ff3bdd9393364c8948c3a09a18d93be9ae5c";
    let more = "namespace acme { inline int pick(long){ return 6; } }
namespace legacy { using ::acme::pick; }
int c(){ return legacy::pick(1L); }\n";
    let policy = "stay @436e2029975623034b50f2348d71ff3bdd9393364c8948c3a09a18d93be9ae5c\n";
    let program = Program { more: Some(more), policy, ..forwards("") };
    for standard in STANDARDS {
        let (summary, patch) = run_passes("same-key", standard, &program, 57, &["3"]);
        assert!(patch.contains("using ::acme::pick;"), "{patch}");
        let mut made = rows(&summary, "created_units").iter();
        assert!(made.any(|row| get_str(row, "unit") == Some(KEY)), "{summary:?}");
        let (movers, stayers) = sides(&summary);
        assert_eq!(movers.len(), 4, "{standard} {movers:?}");
        // The stayer is counted once, and the forwarder on neither side.
        assert!(!movers.contains(KEY), "{standard} {movers:?}");
        assert_eq!(stayers, BTreeMap::from([(KEY, ("legacy::pick", "S3:policy"))]), "{standard}");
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
