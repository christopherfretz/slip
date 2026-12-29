//! WP-774, whole runs: a class template whose constructor has a constraint,
//! so that the compiler makes a deduction guide with that constraint.
//!
//! The names the constraint finds are compared in `<order>`. Since Kiln WP-5685
//! the guide's satisfaction has an account, with one place that was not judged
//! (`substitution/unaccounted`). Before, it had none (`substitution/no-account`)
//! and the engine and the site ladders accepted no reader with it. They publish
//! the right programs now, as the ordinary mode did before. They publish none
//! of the wrong ones.
//!
//! The values are those of g++ 13 and clang 19. For the wrong twins of the
//! first part clang 19 has none after the move, because it still picks the
//! constrained constructor's guide and rejects them; `three-classes` it rejects
//! as written too.
use super::trait_builtin_constrained::{assert_gcc13_exits, run_and_check_value};
use super::wp438_judge::run_configured;
use super::wp463_ladders::rows;
use super::wp584_compilers::published;
use super::wp636_stays::control;
use super::*;

const STANDARDS: [&str; 2] = ["c++20", "c++23"];
const ORDINARY: &[&str] = &[];
const LADDERS: &[&str] = &["--site-ladders"];
const ENGINE: &[&str] = &["--judged-control"];

/// The file the unclaimed name was reduced to, from `<ranges>` of libstdc++
/// 16.1: `tuple()` deduces through the guide of the constrained constructor.
const SMALL: &str = "\
template <class T> constexpr bool dc = true;
template <class... E> struct tuple {
  tuple() requires (dc<E> && ...);
  tuple(E...);
};
using A = decltype(tuple());
namespace legacy { struct S { int n = 3; }; }
int main() { legacy::S s; return s.n; }
";

/// Other constraints a compiler-made guide can have: the name, and `SMALL` with
/// that constraint.
fn forms() -> Vec<(&'static str, String)> {
    const CONSTRUCTOR: &str = "tuple() requires (dc<E> && ...);";
    const DEDUCED: &str = "using A = decltype(tuple());";
    let with = |from: &str, to: &str| {
        assert_eq!(SMALL.matches(from).count(), 1, "{from}");
        SMALL.replace(from, to)
    };
    let class = SMALL.find("template <class... E>").unwrap()..SMALL.find(DEDUCED).unwrap();
    let mut aggregate = with(DEDUCED, "using A = decltype(agg{1});");
    aggregate.replace_range(
        class,
        "template <class A, class... C> requires (dc<A> && ... && dc<C>) struct agg { A a; };\n",
    );
    vec![
        ("or", with(CONSTRUCTOR, "tuple() requires (dc<E> || ...);")),
        ("initial-operand", with(CONSTRUCTOR, "tuple() requires (true && ... && dc<E>);")),
        // These two find no name that is recorded for the guide's template, at
        // any Clang level, so nothing was unclaimed here before WP-774 either.
        ("no-pack", with(CONSTRUCTOR, "tuple() requires (dc<int>);")),
        ("sizeof-pack", with(CONSTRUCTOR, "tuple() requires (sizeof...(E) == 0);")),
        (
            "constructor-template",
            with(CONSTRUCTOR, "template <class... X> tuple(X...) requires (dc<X> && ...);"),
        ),
        ("written-guide-beside", with(DEDUCED, &format!("tuple(int) -> tuple<int>;\n{DEDUCED}"))),
        // At Clang level 19 this one has no recorded name either: it changes
        // with WP-774 at level 22 only (`run_with_gcc`).
        ("aggregate", aggregate),
    ]
}

/// `acme::operator@` is a better match than the global `operator*` when `@` is
/// `*`, and says no.
const TUP: &str = "\
template <class T> struct B { constexpr operator bool() const { return true; } };
template <class T> constexpr B<T> dc{};
template <class T, class U> constexpr bool operator*(B<T>, B<U>) { return true; }
template <class... E> struct tup {
  tup(E...) requires (dc<E> * ...);
  static constexpr int n = 7;
};
template <> struct tup<void> { tup(...); static constexpr int n = 50; };
tup(...) -> tup<void>;
namespace legacy { }
namespace acme { template <class T> constexpr bool operator@(B<T>, B<T>) { return false; } }
";
const USES_TUP: &str = "\
namespace legacy { struct S { int v; }; }
int main() { return decltype(tup(legacy::S{}, legacy::S{}))::n; }
";

/// Three classes through one guide, and two functions that are no templates:
/// `<order>` has the same set of names in both images (`spec/digest.md` §2.4,
/// "The template-keyed swap").
const THREE: &str = "\
struct A { };
struct A1 : A { };
template <class T> struct B : A1 { constexpr operator bool() const { return true; } };
template <class T> constexpr B<T> dc{};
constexpr bool operator*(A, A) { return true; }
template <class... E> struct tup {
  tup(E...) requires (dc<E> * ...);
  static constexpr int n = 7;
};
template <> struct tup<void> { tup(...); static constexpr int n = 50; };
tup(...) -> tup<void>;
namespace legacy { }
namespace acme { constexpr bool operator*(A1, A1) { return false; } struct Q { }; }
namespace third { struct R { }; }
";
const USES_THREE: &str = "\
namespace legacy { struct S { int v; }; }
int main() {
  return decltype(tup(legacy::S{}, legacy::S{}))::n
      + 0 * (decltype(tup(acme::Q{}, acme::Q{}))::n + decltype(tup(third::R{}, third::R{}))::n);
}
";

/// The rows for which the engine keeps units where they are, as (kind, cause).
/// The cause is that of the image as written.
fn refusals(summary: &Value) -> Vec<(String, String)> {
    refusals_at("pre", summary)
}

/// The same with the cause of the image `side`, `pre` or `post`.
pub(super) fn refusals_at(side: &str, summary: &Value) -> Vec<(String, String)> {
    rows(control(summary), "stays")
        .iter()
        .flat_map(|stay| rows(get_field(stay, "unpublished").unwrap(), "readers"))
        .flat_map(|reader| rows(reader, "rows"))
        .map(|row| {
            let evidence = get_field(row, "evidence").unwrap();
            // The comparison refuses a reader with a text and no finding.
            if let Some(text) = evidence.as_str() {
                return (text.to_owned(), String::new());
            }
            let what = get_field(evidence, side).and_then(|at| get_str(at, "what"));
            (get_str(evidence, "kind").unwrap().to_owned(), what.unwrap_or_default().to_owned())
        })
        .collect()
}

/// The cause of a guide's satisfaction (Kiln WP-5685; `no-account` before it).
const ACCOUNT: &str = "unaccounted substitution/unaccounted";

/// `m.cpp` includes the read-only `dep/shape.h`.
fn run_with_header(
    tag: &str,
    standard: &str,
    header: &str,
    owned: &str,
    options: &[&str],
) -> (case_scratch::Scratch, Value) {
    let root = test_root(tag);
    let source = format!("#include \"dep/shape.h\"\n{owned}");
    let flag = format!("\"-std={standard}\"");
    let files = [("dep/shape.h", header)];
    let summary = run_configured(&root, "40", &source, "", &files, options, |db| {
        let raw = fs::read_to_string(db).unwrap();
        fs::write(db, raw.replace("\"-std=c++20\"", &flag)).unwrap();
    });
    (root, summary)
}

/// What clang 19 makes of `m.cpp` in `dir`: its exit code, or `None` if it does
/// not compile.
fn clang_exit(standard: &str, dir: &Path) -> Option<i32> {
    let program = dir.join("prog_clang");
    let mut clang = oracle::oracle().link();
    clang.arg(format!("-std={standard}")).arg("-w").arg(dir.join("m.cpp"));
    let output = clang.arg("-o").arg(&program).output().unwrap();
    if !output.status.success() {
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(errors.contains(" error: "), "{errors}");
        return None;
    }
    proc::program(&program).status().unwrap().code()
}

/// The program returns 7 as written and 50 when everything moves with g++ 13,
/// and `clang` with clang 19.
fn assert_changes(
    tag: &str,
    standard: &str,
    root: &Path,
    (header, owned): (&str, &str),
    clang: [Option<i32>; 2],
) {
    if oracle::find_subject(&["g++-13"]).is_none() {
        eprintln!("{tag}: no g++-13 on the PATH, `g++` checks the values");
    }
    assert_gcc13_exits(&format!("{tag}-before"), standard, &root.join("src"), 7);
    let moved = root.join("moved");
    fs::create_dir_all(moved.join("dep")).unwrap();
    fs::write(moved.join("dep/shape.h"), header).unwrap();
    let image = format!("#include \"dep/shape.h\"\n{}", owned.replace("legacy", "acme"));
    fs::write(moved.join("m.cpp"), image).unwrap();
    assert_gcc13_exits(&format!("{tag}-moved"), standard, &moved, 50);
    let values = [root.join("src"), moved].map(|dir| clang_exit(standard, &dir));
    assert_eq!(values, clang, "{tag}: clang");
}

/// Both keep their value, which `run_and_check_value` has both compilers say of
/// the published image. The second deduces with `S` itself.
#[test]
fn a_right_program_with_a_synthesized_guides_constraint_moves() {
    let right = format!("{}{USES_TUP}", TUP.replace('@', "%"));
    for standard in STANDARDS {
        for (name, source, value) in [("small", SMALL, 3), ("right", right.as_str(), 7)] {
            for (mode, options) in
                [("engine", ENGINE), ("ladders", LADDERS), ("ordinary", ORDINARY)]
            {
                let tag = format!("guide-rows-{name}-{mode}-{standard}");
                let (summary, patch) =
                    run_and_check_value(&tag, standard, source, "", options, value);
                assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
                assert!(!patch.is_empty(), "{tag}: {summary:?}");
            }
        }
    }
}

/// A judged run of `source` with g++ 13 as the compiler of the database. Slip
/// then parses at Clang level 22, and the guide of a constrained class has the
/// names of its constraint recorded. With Clang 19 as the compiler it parses at
/// level 19, where the front end records none for it.
fn run_with_gcc(tag: &str, standard: &str, source: &str) -> (Value, String) {
    let root = test_root(tag);
    let gcc = oracle::find_subject(&["g++-13", "g++"]).expect("a g++ on the PATH");
    let summary = run_configured(&root, "40", source, "", &[], ENGINE, |db| {
        let raw = fs::read_to_string(db).unwrap();
        let clang = oracle::oracle().as_command_word().to_str().unwrap();
        let raw = raw.replace(clang, gcc.path().to_str().unwrap());
        fs::write(db, raw.replace("\"-std=c++20\"", &format!("\"-std={standard}\""))).unwrap();
    });
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    (summary, patch)
}

/// Whatever the constraint looks like, the file is published in every mode.
#[test]
fn every_form_of_a_synthesized_guides_constraint_moves() {
    for standard in STANDARDS {
        for (name, source) in forms() {
            for (mode, options) in
                [("engine", ENGINE), ("ladders", LADDERS), ("ordinary", ORDINARY)]
            {
                let tag = format!("guide-rows-form-{name}-{mode}-{standard}");
                let (summary, patch) = run_and_check_value(&tag, standard, &source, "", options, 3);
                assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
                assert!(!patch.is_empty(), "{tag}: {summary:?}");
            }
            if name == "aggregate" {
                let tag = format!("guide-rows-form-{name}-gcc-{standard}");
                let (summary, patch) = run_with_gcc(&tag, standard, &source);
                assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
                assert!(!patch.is_empty(), "{tag}: {summary:?}");
            }
        }
    }
}

/// `main` returns 7 as written and 50 when `S` moves, so nothing may be
/// published.
#[test]
fn a_synthesized_guides_wrong_twin_is_never_published() {
    let _back_out = back_out::back_out();
    let twins = [
        ("fold", TUP.replace('@', "*"), USES_TUP, [Some(7), None]),
        ("three-classes", THREE.to_owned(), USES_THREE, [None, None]),
    ];
    for standard in STANDARDS {
        for (name, header, owned, clang) in &twins {
            for (mode, options, stop) in [
                ("engine", ENGINE, "base_verified"),
                ("ladders", LADDERS, "base_verified"),
                ("ordinary", ORDINARY, "base_verified"),
            ] {
                let tag = format!("guide-rows-wrong-{name}-{mode}-{standard}");
                let (root, summary) = run_with_header(&tag, standard, header, owned, options);
                assert_eq!(get_str(&summary, "stop_reason"), Some(stop), "{tag}: {summary:?}");
                let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
                assert!(patch.is_empty(), "{tag}: published\n{patch}");
                if mode != "engine" {
                    continue;
                }
                let refused = refusals(&summary);
                let has = |kind: &str, cause: Option<&str>| {
                    refused.iter().any(|(k, w)| k == kind && cause.is_none_or(|c| c == w))
                };
                assert!(has("Changed", None), "{tag}: main() changed: {refused:?}");
                assert!(has("DerivedIndeterminate", Some(ACCOUNT)), "{tag}: {refused:?}");

                assert_changes(&tag, standard, &root, (header, owned), *clang);
            }
        }
    }
}

/// After the move the guide's constraint meets one more candidate, and asking
/// whether it fits instantiates `K<int>` and what `K` uses, earlier than
/// before. `@K@` is what the program can see of that.
const EARLIER: &str = "\
template <class T, class U> struct dep_s { using type = U; };
template <class T, class U> using dep_t = typename dep_s<T, U>::type;
@K@
struct B { };
constexpr int hit(const B&) { return 1; }
namespace legacy { }
namespace acme { constexpr int hit(const K<int>&) { return 1; } }
";
const DEDUCES: &str = "\
namespace legacy { struct E : B { int v; }; }
template <class T> struct G { G(T) requires (requires { hit(T{}); }) { } };
using X = decltype(G(legacy::E{}));
@USE@
";
/// The order of start-up, as the name, `@K@` and `@USE@`. Of these programs no
/// row says that something changed: every one is undecided.
const START: [(&str, &str, &str); 3] = [
    (
        "static-member",
        "inline int n = 7;
template <class T> struct St { static int v; };
template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 50 : 7);
template <class T> struct K { static constexpr int *p = &St<dep_t<T, long>>::v; char c[p ? 1 : 2]; };",
        "int *pa = &St<int>::v; int *pb = &St<long>::v; int zz = sizeof(K<int>);
int main() { return n; }",
    ),
    (
        "auto-function",
        "inline int n = 7;
template <class T> struct St { static int v; };
template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 50 : 7);
template <class T> auto touch() { return &St<T>::v; }
template <class T> struct K { char c[sizeof(touch<dep_t<T, long>>())]; };",
        "int *pa = &St<int>::v; int *pb = &St<long>::v; int zz = sizeof(K<int>);
int main() { return n; }",
    ),
    (
        "constructor-attribute",
        "inline int n = 7;
template <class T> __attribute__((constructor)) void reg() { n = sizeof(T) == 4 ? 50 : 7; }
template <class T> auto touch() { return &reg<T>; }
template <class T> struct K { char c[sizeof(touch<dep_t<T, long>>())]; };",
        "void (*pa)() = &reg<int>; void (*pb)() = &reg<long>; int zz = sizeof(K<int>);
int main() { return n; }",
    ),
];
/// What is asked of `Later` before it is complete, and kept.
const KEPT: [(&str, &str, &str); 3] = [
    (
        "partial-specialization",
        "struct Later;
template <class T, class = void> struct full { static constexpr int value = 50; };
template <class T> struct full<T, decltype(void(sizeof(T)))> { static constexpr int value = 7; };
template <class T> struct K { char c[full<dep_t<T, Later>>::value]; };",
        "struct Later { };
int zz = sizeof(K<int>);
int main() { return full<Later>::value; }",
    ),
    (
        "concept",
        "struct Later;
template <class T> concept Full = sizeof(T) > 0;
template <class T> struct K { char c[Full<dep_t<T, Later>> ? 1 : 2]; };",
        "struct Later { };
int zz = sizeof(K<int>) > 0;
int main() { return Full<Later> ? 7 : 50; }",
    ),
    (
        "deduced-return-type",
        "struct Later;
template <class T> int sz(char (*)[sizeof(T)]) { return 7; }
template <class T> int sz(...) { return 50; }
template <class T> auto au() { return sz<T>(0); }
template <class T> struct K { char c[sizeof(au<dep_t<T, Later>>())]; };",
        "struct Later { };
int zz = sizeof(K<int>) > 0;
int main() { return au<Later>(); }",
    ),
];

fn earlier(shape: &str, uses: &str) -> (String, String) {
    (EARLIER.replace("@K@", shape), DEDUCES.replace("@USE@", uses))
}

/// 7 as written and 50 when everything moves, with either compiler.
const BOTH: [Option<i32>; 2] = [Some(7), Some(50)];
const ORDER: &str = "the initialisers run in another order";

/// The judged engine and the site ladders publish none of the six. With
/// `START` verify has nothing but undecided rows, so the comparison of the
/// compiled code decides (WP-799), and the initialisers run in another order.
#[test]
fn an_earlier_instantiation_by_a_guides_constraint_is_not_published() {
    let _back_out = back_out::back_out();
    for standard in STANDARDS {
        for (programs, ladders, starts) in
            [(START, "reader_not_accepted", true), (KEPT, "base_verified", false)]
        {
            for (name, shape, uses) in programs {
                let (header, owned) = earlier(shape, uses);
                for (mode, options, stop) in
                    [("engine", ENGINE, "base_verified"), ("ladders", LADDERS, ladders)]
                {
                    let tag = format!("guide-rows-earlier-{name}-{mode}-{standard}");
                    let (root, summary) = run_with_header(&tag, standard, &header, &owned, options);
                    assert_eq!(get_str(&summary, "stop_reason"), Some(stop), "{tag}: {summary:?}");
                    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
                    assert!(patch.is_empty(), "{tag}: published\n{patch}");
                    if mode == "engine" {
                        assert_changes(&tag, standard, &root, (&header, &owned), BOTH);
                        let refused = refusals(&summary);
                        let order = |(why, _): &(String, String)| why.contains(ORDER);
                        let changed = |(kind, _): &(String, String)| kind.ends_with("Changed");
                        assert_eq!(refused.iter().any(order), starts, "{tag}: {refused:?}");
                        assert_eq!(refused.iter().any(changed), !starts, "{tag}: {refused:?}");
                    }
                }
            }
        }
    }
}

/// The ordinary mode looks at changed rows only. It publishes nothing of the
/// three, which have one.
#[test]
fn what_a_guides_constraint_keeps_too_early_is_refused_in_the_ordinary_mode() {
    for standard in STANDARDS {
        for (name, shape, uses) in KEPT {
            let (header, owned) = earlier(shape, uses);
            let tag = format!("guide-rows-kept-{name}-{standard}");
            let (root, summary) = run_with_header(&tag, standard, &header, &owned, ORDINARY);
            assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"), "{tag}");
            let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
            assert!(patch.is_empty(), "{tag}: published\n{patch}");
        }
    }
}

/// KNOWN WRONG, not a wanted result, and the same before WP-774: the ordinary
/// mode publishes an image whose only rows are undecided, 50 for 7 here. The
/// engine publishes none of these programs (the test before the last).
#[test]
fn known_wrong_a_start_up_order_that_a_guides_constraint_changes_is_published_by_the_ordinary_mode()
{
    for standard in STANDARDS {
        for (name, shape, uses) in START {
            let (header, owned) = earlier(shape, uses);
            let tag = format!("guide-rows-start-{name}-{standard}");
            let (root, summary) = run_with_header(&tag, standard, &header, &owned, ORDINARY);
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
            let image = published(&root);
            assert_eq!(
                fs::read_to_string(&image).unwrap(),
                format!("#include \"dep/shape.h\"\n{}", owned.replace("legacy", "acme")),
                "{tag}"
            );
            assert_changes(&tag, standard, &root, (&header, &owned), BOTH);
        }
    }
}
