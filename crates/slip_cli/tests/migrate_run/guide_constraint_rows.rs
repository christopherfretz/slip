//! WP-774, whole runs: a class template whose constructor has a constraint,
//! so that the compiler makes a deduction guide with that constraint.
//!
//! The names the constraint finds are compared in `<order>` now. In the judged
//! engine that is one refusal fewer, not a published file: the guide's
//! satisfaction has no account (`substitution/no-account`), and the engine
//! accepts no reader with it. The ordinary mode published the small file and
//! the right twin before, and still does.
//!
//! The values are g++ 13's. Clang 19 rejects the wrong twins of the first part
//! after the move, because it still picks the constrained constructor's guide.
//! It gives the same values as g++ for the six programs of the second.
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
        // At Clang level 19 the class's own check has the recorded names, and
        // the guide's equal check has none: this one changes with WP-774 at
        // level 22 only (`run_with_gcc`).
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
            let what = get_field(evidence, side).and_then(|at| get_str(at, "what"));
            (get_str(evidence, "kind").unwrap().to_owned(), what.unwrap_or_default().to_owned())
        })
        .collect()
}

const NO_ACCOUNT: &str = "unaccounted substitution/no-account";

/// The engine names the missing account, and no name that nothing claims.
fn only_the_account(tag: &str, summary: &Value) {
    let refused = refusals(summary);
    assert!(!refused.is_empty(), "{tag}: {summary:?}");
    for (kind, what) in &refused {
        assert_eq!((kind.as_str(), what.as_str()), ("DerivedIndeterminate", NO_ACCOUNT), "{tag}");
    }
}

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

/// The program returns 7 as written and 50 when everything moves.
fn assert_changes(tag: &str, standard: &str, root: &Path, header: &str, owned: &str) {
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
}

#[test]
fn a_synthesized_guides_constraint_leaves_only_the_missing_account() {
    let right = format!("{}{USES_TUP}", TUP.replace('@', "%"));
    for standard in STANDARDS {
        // The engine keeps `S` where it is in both. The first file is accepted
        // then. The second, which deduces with `S` itself, still is not.
        for (name, source, value, kept) in
            [("small", SMALL, 3, "base_verified"), ("right", right.as_str(), 7, "rejected")]
        {
            for (mode, options, stop, publishes) in [
                ("engine", ENGINE, kept, false),
                ("ladders", LADDERS, "reader_not_accepted", false),
                ("ordinary", ORDINARY, "refusal_free", true),
            ] {
                let tag = format!("guide-rows-{name}-{mode}-{standard}");
                let (summary, patch) =
                    run_and_check_value(&tag, standard, source, "", options, value);
                assert_eq!(get_str(&summary, "stop_reason"), Some(stop), "{tag}: {summary:?}");
                assert_eq!(!patch.is_empty(), publishes, "{tag}:\n{patch}");
                if mode == "engine" {
                    only_the_account(&tag, &summary);
                }
            }
        }
    }
}

/// A judged run of `source` with g++ 13 as the compiler of the database. Slip
/// then parses at Clang level 22, and the guide of a constrained class has the
/// names of its constraint recorded. With Clang 19 as the compiler it parses at
/// level 19. The names of the aggregate's constraint are then recorded for the
/// class, whose constraint is checked first; the guide's check of the same
/// constraint with the same arguments is answered from a cache and records
/// nothing. A guide whose constructor has its own constraint, or is a template,
/// does get names at level 19.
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

/// Whatever the constraint looks like, the engine refuses for the account
/// alone, and the ordinary mode publishes the file.
#[test]
fn every_form_of_a_guides_constraint_leaves_only_the_missing_account() {
    for standard in STANDARDS {
        for (name, source) in forms() {
            let tag = format!("guide-rows-form-{name}-engine-{standard}");
            let (summary, patch) = if name == "aggregate" {
                run_with_gcc(&tag, standard, &source)
            } else {
                run_and_check_value(&tag, standard, &source, "", ENGINE, 3)
            };
            assert_eq!(
                get_str(&summary, "stop_reason"),
                Some("base_verified"),
                "{tag}: {summary:?}"
            );
            assert!(patch.is_empty(), "{tag}: published\n{patch}");
            only_the_account(&tag, &summary);

            let tag = format!("guide-rows-form-{name}-ordinary-{standard}");
            let (summary, patch) = run_and_check_value(&tag, standard, &source, "", ORDINARY, 3);
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
            assert!(!patch.is_empty(), "{tag}: {summary:?}");
        }
    }
}

/// `main` returns 7 as written and 50 when `S` moves, so nothing may be
/// published.
#[test]
fn a_synthesized_guides_wrong_twin_is_never_published() {
    let twins = [
        ("fold", TUP.replace('@', "*"), USES_TUP),
        ("three-classes", THREE.to_owned(), USES_THREE),
    ];
    for standard in STANDARDS {
        for (name, header, owned) in &twins {
            for (mode, options, stop) in [
                ("engine", ENGINE, "base_verified"),
                ("ladders", LADDERS, "base_verified"),
                ("ordinary", ORDINARY, "verify_rejected"),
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
                assert!(has("DerivedIndeterminate", Some(NO_ACCOUNT)), "{tag}: {refused:?}");

                assert_changes(&tag, standard, &root, header, owned);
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

/// The judged engine and the site ladders publish none of the six. With
/// `START` the engine has nothing but undecided rows to refuse them for.
/// A rule that accepts an undecided reader because its rows are equal must
/// therefore not be used without a comparison of the compiled code.
#[test]
fn an_earlier_instantiation_by_a_guides_constraint_is_not_published() {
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
                        assert_changes(&tag, standard, &root, &header, &owned);
                        let refused = refusals(&summary);
                        let account = |(_, cause): &(String, String)| cause == NO_ACCOUNT;
                        let changed = |(kind, _): &(String, String)| kind.ends_with("Changed");
                        assert_eq!(refused.iter().any(account), starts, "{tag}: {refused:?}");
                        assert_eq!(refused.iter().any(changed), !starts, "{tag}: {refused:?}");
                    }
                }
            }
        }
    }
}

/// The ordinary mode looks at changed rows only. It refuses the three with one.
#[test]
fn what_a_guides_constraint_keeps_too_early_is_refused_in_the_ordinary_mode() {
    for standard in STANDARDS {
        for (name, shape, uses) in KEPT {
            let (header, owned) = earlier(shape, uses);
            let tag = format!("guide-rows-kept-{name}-{standard}");
            let (root, summary) = run_with_header(&tag, standard, &header, &owned, ORDINARY);
            assert_eq!(get_str(&summary, "stop_reason"), Some("verify_rejected"), "{tag}");
            let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
            assert!(patch.is_empty(), "{tag}: published\n{patch}");
        }
    }
}

/// KNOWN WRONG, not a wanted result, and the same before WP-774: the ordinary
/// mode publishes an image whose only rows are undecided, 50 for 7 here.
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
            assert_changes(&tag, standard, &root, &header, &owned);
        }
    }
}
