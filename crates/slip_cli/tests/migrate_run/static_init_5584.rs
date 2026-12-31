//! WP-903 (`docs/wp/WP-903.md`): what the front end's evaluation of every variable of static
//! storage (Kiln WP-5584) changes for a run.
use super::built::{gcc, gcc_13};
use super::emitted_images::{Compiler, clang, compiled_by, gccs};
use super::wp438_judge::run_switched;
use super::wp584_compilers::{code_at, published};
use super::wp630_flipped_value::{findings_of, hand_report};
use super::*;

const MODES: [&str; 2] = ["--site-ladders", "--judged-control"];
const STAY: &str = "stay legacy::stays\n";

/// `m` is initialized by a `constexpr` function, or constructor, that is defined after it in
/// the same namespace block, and `stays` stays between the two.
const FUNCTION: [&str; 3] =
    ["constexpr int h();\nint m = h();", "constexpr int h() { return 5; }", "m"];
const CONSTRUCTOR: [&str; 3] =
    ["struct C { int v; constexpr C(int); };\nC m(5);", "constexpr C::C(int x) : v(x) {}", "m.v"];
/// The function is defined before `m`.
const EARLY: [&str; 3] = ["constexpr int h() { return 5; }\nint m = h();", "int n = h();", "m"];

fn source([before, behind, read]: [&str; 3]) -> String {
    format!(
        "namespace legacy {{\n{before}\nint stays() {{ return 0; }}\n{behind}\n}}\n\
         int main() {{ return legacy::{read} + legacy::stays(); }}\n"
    )
}

/// The right image: `stays` keeps its namespace, and so the block ends before it.
fn image([before, behind, read]: [&str; 3]) -> String {
    format!(
        "namespace acme {{\n{before}\n}} namespace legacy {{ int stays() {{ return 0; }} }} \
         namespace acme {{\n{behind}\n}}\n\
         int main() {{ return acme::{read} + legacy::stays(); }}\n"
    )
}

/// `file` returns 5 with every compiler.
fn returns_5(at: &str, standard: &str, root: &Path, file: &Path, compilers: &[Compiler]) {
    for compiler in compilers {
        let code = code_at(standard, root, (compiler.build)(), file);
        assert_eq!(code, Some(5), "{at}: {} by {}", file.display(), compiler.name);
    }
}

/// A limit since the pin of WP-903. The front end evaluates `m` again at the end of the
/// outermost namespace block, as Clang does, and there the function is defined. In the image
/// the block ends before `stays`, so `m` has no value there, and its unit `value`
/// (`spec/digest-kinds.md` §11.3) differs. With a database that names g++ the image was
/// published before, and it is right: g++ evaluates `m` at the end of the unit, and all
/// compilers give 5. With one that names Clang the run held it back before too, because `m`
/// goes from `.data` to `.bss`.
///
/// Where the function is defined before `m`, the same split is published.
#[test]
fn wp903_known_loss_a_split_block_before_a_later_constexpr_definition_is_held() {
    let _back_out = back_out::back_out();
    let databases: Vec<_> = gccs("a variable whose constexpr function is defined later")
        .into_iter()
        .chain([clang()])
        .collect();
    let compilers: Vec<_> = gccs("the values of the image").into_iter().chain([clang()]).collect();
    for (name, program, lost) in
        [("function", FUNCTION, true), ("constructor", CONSTRUCTOR, true), ("early", EARLY, false)]
    {
        for standard in ["c++17", "c++23"] {
            for database in &databases {
                for mode in MODES {
                    let at = format!("wp903-split-{name}-{}-{standard}{mode}", database.name);
                    let root = test_root(&at);
                    let options = ["--closed-world", mode];
                    let (code, said, summary) = run_switched(
                        &root,
                        "40",
                        &source(program),
                        STAY,
                        &[],
                        (&options, standard),
                        |db| compiled_by(db, database.path.to_str().unwrap()),
                        None,
                    );
                    assert_eq!(code, 0, "{at}: {said}");
                    returns_5(&at, standard, &root, &root.join("src/m.cpp"), &compilers);
                    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
                    let stop = get_str(&summary, "stop_reason");
                    if !lost {
                        assert_eq!(stop, Some("refusal_free"), "{at}: {said}");
                        assert!(patch.contains("namespace acme"), "{at}: {patch}");
                        returns_5(&at, standard, &root, &published(&root), &compilers);
                        continue;
                    }
                    assert_eq!((stop, &*patch), (Some("base_verified"), ""), "{at}: {said}");
                    if mode == "--judged-control" {
                        let why = if database.name == "clang" {
                            "`.data` became `.bss`"
                        } else {
                            "`acme::m::<value>`"
                        };
                        assert!(said.contains(why), "{at}: {said}");
                    }
                    let by_hand = root.join("by_hand.cpp");
                    fs::write(&by_hand, image(program)).unwrap();
                    returns_5(&at, standard, &root, &by_hand, &compilers);
                }
            }
        }
    }
}

/// The move makes `acme::f` a candidate, and with it the image alone instantiates `USE`.
/// `legacy::h` calls the same function in both.
const CANDIDATE: &str = "\nnamespace acme {\n\
    template <class T> inline auto g() { USE; return 0; }\n\
    template <class T> auto f(T, long) -> decltype(g<T>()) { return 50; }\n}\n";
const CALLER: &str = "#include \"dep/dep.h\"\n\
    namespace legacy {\nstruct S {};\ninline int f(const S &, int) { return 7; }\n\
    template <class T> int h(T t) { return f(t, 0); }\n}\n\
    int n;\nint main() { legacy::h(legacy::S()); return n; }\n";

/// `pick(1)` is 1 for the front end and for Clang. g++ gives up a loop of more than 262144
/// turns, and runs it at start-up.
const PICK: &str = "extern int n;\n\
    constexpr int pick(int v) {\n\
    if (!__builtin_is_constant_evaluated()) ++n;\n\
    for (int i = 0; i < 300000; ++i) {}\nreturn v; }\n";
/// g++ fills an array at start-up when the constructor of its elements asks whether it is
/// evaluated as a constant.
const ELEMENT: &str = "extern int n;\n\
    struct P { constexpr P(int v) : v(v) { if (!__builtin_is_constant_evaluated()) ++n; } int v; };\n";

fn dependency(before: &str, entity: &str, used: &str) -> String {
    format!("{before}{entity}{}", CANDIDATE.replace("USE", used))
}

/// The exit code of the source, and that of the published image if there is one. One
/// pass that publishes none ends with its conflicts.
fn moved(
    at: &str,
    database: &Compiler,
    options: &[&str],
    main: &str,
    dep: &str,
) -> (Option<i32>, Option<i32>) {
    let root = test_root(at);
    let (code, said, summary) = run_switched(
        &root,
        "40",
        main,
        "",
        &[("dep/dep.h", dep)],
        (options, "c++17"),
        |db| compiled_by(db, database.path.to_str().unwrap()),
        None,
    );
    let source = code_at("c++17", &root, (database.build)(), &root.join("src/m.cpp"));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let refused = options == ONE_PASS && patch.is_empty();
    assert_eq!(code, i32::from(refused), "{at}: {said}");
    assert_eq!(get_str(&summary, "stop_reason") == Some("conflicts"), refused, "{at}: {said}");
    let image = (!patch.is_empty())
        .then(|| code_at("c++17", &root, (database.build)(), &published(&root)).unwrap());
    (source, image)
}

fn databases(what: &str) -> Vec<Compiler> {
    gccs(what).into_iter().chain([clang()]).collect()
}

const WHAT: &str = "a constant that g++ computes at start-up";

/// The front end's value of a variable is what its own evaluation gives, and not what the
/// compiler of the database does. The program demands no constant here, so the definition
/// that the image alone has keeps the mark *emitted unreferenced* (`spec/digest.md` §11,
/// "The mark"), and verify refuses the image: with g++ it returns 1 and 2, and not 0.
#[test]
fn wp903_a_static_value_that_gcc_computes_at_start_up_keeps_the_mark() {
    let _back_out = back_out::back_out();
    let scalar = "template <class T> struct Tr { static int r; };\n\
                  template <class T> int Tr<T>::r = pick(1);";
    let array = "template <class T> struct Tr { static P r[2]; };\n\
                 template <class T> P Tr<T>::r[2] = {1, 2};";
    for (name, by_gcc, before, entity) in
        [("scalar", 1, PICK, scalar), ("array", 2, ELEMENT, array)]
    {
        let dep = dependency(before, entity, "(void)&Tr<T>::r");
        for database in &databases(WHAT) {
            for mode in MODES {
                let at = format!("wp903-start-{name}-{}{mode}", database.name);
                let options = ["--closed-world", mode];
                assert_eq!(moved(&at, database, &options, CALLER, &dep), (Some(0), None), "{at}");
            }
        }
        let others: Vec<_> = gcc_13(WHAT).into_iter().chain(gcc(WHAT)).collect();
        for standard in ["c++17", "c++23"] {
            let tag = format!("wp903-start-{name}-{standard}");
            let (report, values) = hand_report(&others, &tag, standard, CALLER, &dep);
            let mut expected = vec![by_gcc; others.len()];
            expected.push(0);
            assert_eq!(values, expected, "{tag}: the image by each g++, and by clang++");
            let findings = findings_of(&report);
            let row = "derived_only_post Tr<acme::S>::r::<definition>";
            assert!(findings.iter().any(|found| found == row), "{tag}: {findings:?}");
        }
    }
}

/// The same variable in its other forms. Each is held back with every database but the
/// static local, which starts at the first call: nothing calls it.
#[test]
fn wp903_the_other_variables_that_gcc_computes_at_start_up_are_held() {
    other_forms("old-loop", &["--closed-world"], |name, _| (name == "static-local").then_some(0));
}

/// The same forms in one pass that the outcome digest decides. A stated limit
/// (`spec/landed/migrate/WP-1018.md` §3): the front end has the value of each, the digest
/// is equal, and the image is published. g++ computes four of them at start-up, and there
/// the program returns 1 for 0.
#[test]
fn limit_other_compiler_a_variable_that_gcc_computes_at_start_up_is_published() {
    other_forms("one-pass", &ONE_PASS, |name, database| match name {
        "reads-a-global" => None,
        "thread-local" | "static-local" => Some(0),
        _ => Some(i32::from(database != clang().name)),
    });
}

/// `after` is the exit code of the published image of a form with a database, if there is one.
fn other_forms(mode: &str, options: &[&str], after: impl Fn(&str, &str) -> Option<i32>) {
    let member = "(void)&Tr<T>::r";
    let reads = "extern int n, side;\nconstexpr int pick(int v) { return v ? v : (n += side); }\n";
    let main = CALLER.replace("int n;\n", "int side = 1;\nint n;\n");
    for (name, before, entity, used) in [
        (
            "reads-a-global",
            reads,
            "template <class T> struct Tr { static int r; };\n\
             template <class T> int Tr<T>::r = pick(0);",
            member,
        ),
        ("variable-template", PICK, "template <class T> int r = pick(1);", "(void)&r<T>"),
        (
            "inline-member",
            PICK,
            "template <class T> struct Tr { static inline int r = pick(1); };",
            member,
        ),
        (
            "thread-local",
            PICK,
            "template <class T> struct Tr { static thread_local int r; };\n\
             template <class T> thread_local int Tr<T>::r = pick(1);",
            member,
        ),
        // The front end always had the value of these two.
        (
            "const-member",
            PICK,
            "template <class T> struct Tr { static const int r; };\n\
             template <class T> const int Tr<T>::r = pick(1);",
            member,
        ),
        (
            "const-variable-template",
            PICK,
            "template <class T> const int r = pick(1);",
            "(void)&r<T>",
        ),
        (
            "static-local",
            PICK,
            "template <class T> int local() { static int r = pick(1); return r; }",
            "local<T>()",
        ),
    ] {
        let dep = dependency(before, entity, used);
        for database in &databases(WHAT) {
            let at = format!("wp903-form-{mode}-{name}-{}", database.name);
            let expected = (Some(0), after(name, database.name));
            assert_eq!(moved(&at, database, options, &main, &dep), expected, "{at}");
        }
    }
}

/// Each of these is a constant for every compiler, so the image is right. The program does
/// not demand the constant, and the initializer is not plainly one (`spec/digest.md` §11,
/// "The mark", rule 5), so verify alone refuses it. The outcome digest accepts it.
#[test]
fn wp903_a_const_integral_that_nothing_demands_is_published() {
    for (name, entity, used) in [
        (
            "member",
            "extern int n;\ntemplate <class T> struct Tr { static const unsigned r; };\n\
             template <class T> const unsigned Tr<T>::r = sizeof(T) * 8;",
            "(void)&Tr<T>::r",
        ),
        (
            "variable-template",
            "extern int n;\ntemplate <class T> const unsigned r = sizeof(T) * 8;",
            "(void)&r<T>",
        ),
    ] {
        let dep = dependency("", entity, used);
        for database in &databases(WHAT) {
            let at = format!("wp903-const-{name}-{}", database.name);
            assert_eq!(moved(&at, database, &ONE_PASS, CALLER, &dep), (Some(0), Some(0)), "{at}");
        }
    }
}

/// KNOWN WRONG for one pass that asks no compiler (`--outcome-digest only`): the standard
/// demands a constant of a `const` integral member that is initialized in its class, and g++
/// does not enforce it. The site ladders and the engine compare what the compiler emits, and
/// publish nothing.
#[test]
fn wp903_known_wrong_a_const_member_initialized_in_its_class_is_published_with_gcc() {
    let _back_out = back_out::back_out();
    let dep = dependency(
        PICK,
        "template <class T> struct Tr { static const int r = pick(1); };\n\
         template <class T> const int Tr<T>::r;",
        "(void)&Tr<T>::r",
    );
    for database in &gccs(WHAT) {
        for mode in MODES {
            let at = format!("wp903-in-class-{}{mode}", database.name);
            let options = ["--closed-world", mode];
            assert_eq!(moved(&at, database, &options, CALLER, &dep), (Some(0), None), "{at}");
        }
        let at = format!("wp903-in-class-{}", database.name);
        assert_eq!(moved(&at, database, &ONE_PASS, CALLER, &dep), (Some(0), Some(1)), "{at}");
    }
    let by_clang = moved("wp903-in-class-clang", &clang(), &ONE_PASS, CALLER, &dep);
    assert_eq!(by_clang, (Some(0), Some(0)));
}
