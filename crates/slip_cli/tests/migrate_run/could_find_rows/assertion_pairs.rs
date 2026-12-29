//! A `static_assert` of a class whose operators could find something else: its
//! key and the member list of its class change, and the comparison of the
//! compiled code decides both rows (WP-877, `spec/verify.md` §4 step 2r).

use super::*;

/// The operator that moves in is one more function that the `<` of the
/// assertion could find. The instantiation compares two integers as before.
const INFO: Text = Text {
    w: "struct OS { static constexpr int bits = 3; };
template <class T> struct limit { static constexpr int value = 8; };",
    t: "template <class T> struct Info { static_assert(T::bits < limit<T>::value, \"x\"); };",
    own: "enum Kind { A, B };\nbool operator<(Kind, acme::OS);",
    main: "bool legacy::operator<(legacy::Kind, acme::OS) { return true; }
int main() { return sizeof(acme::Info<acme::OS>) + (legacy::A < acme::OS()); }",
    policy: "",
};

/// The value of the programs that use [`INFO`]'s operator and one class.
const VALUE: i32 = 2;

/// Verify marks the class and `pairs` of its assertions, and accepts neither;
/// the compiled code is equal, and the image is published with one row for each
/// pair and one for the class.
fn released_pairs(ran: &Ran, compiler: &Compiler, value: i32, class: &str, pairs: usize) {
    moved(ran, compiler, "c++17", [value, value]);
    let (counters, findings) = judged(ran, "/m.cpp");
    let count = |name: &str| counters.get(name).copied().unwrap_or(0);
    let marked = ["sets_only", "assertion_pairs", "accepted"].map(count);
    assert_eq!(marked, [1, pairs as u64, 0], "{}: {counters:?}", ran.at);
    let kinds: Vec<_> = findings.iter().map(|&(kind, _)| kind).collect();
    let mut want = vec![FindingKind::Changed];
    want.extend(vec![FindingKind::Removed; pairs]);
    want.extend(vec![FindingKind::Added; pairs]);
    assert_eq!(kinds, want, "{}: {findings:?}", ran.at);
    let [reader] = rows(&ran.summary, "emitted") else { panic!("{}: {}", ran.at, ran.said) };
    let undecided = get_field(reader, "undecided").unwrap();
    let mut said: Vec<_> = rows(undecided, "differing")
        .iter()
        .map(|row| ["row", "class", "why"].map(|field| get_str(row, field).unwrap()))
        .collect();
    said.sort_unstable();
    let mut listed = vec![["changed", class, "member assertion under two keys"]];
    listed.extend(vec![["removed+added", class, "one assertion under two keys"]; pairs]);
    assert_eq!(said, listed, "{}", ran.at);
    let all = get_field(&ran.summary, "released_by_code_comparison").unwrap();
    let released = get_u64(get_field(all, "rows").unwrap(), class);
    assert_eq!(released, Some(1 + pairs as u64), "{}: {all:?}", ran.at);
}

/// Verify alone refuses the first image, no assertion is paired, and the
/// program is as it was. `why`: the counter that says so.
fn no_pair(ran: &Ran, compiler: &Compiler, before: i32, why: (&str, u64)) {
    refused_for(ran, compiler, "c++17", before, why);
    assert_eq!(counter(ran, "assertion_pairs"), 0, "{}", ran.at);
}

#[test]
fn assertion_in_a_class_template_is_one_row() {
    for compiler in compilers() {
        let ran = INFO.run("assertion", &compiler, "c++17", &[]);
        released_pairs(&ran, &compiler, VALUE, "site_is_a_class", 1);
        let stdout = fs::read_to_string(ran.root.join("stdout")).unwrap();
        assert!(stdout.contains(" 2 movers, 0 stayers,"), "{}: {stdout}", ran.at);
        let line = stdout.lines().find(|line| line.contains(": removed+added `")).unwrap();
        assert!(line.starts_with("released, site_is_a_class: "), "{line}");
        assert!(line.contains("/dep/t.h:4: removed+added `acme::Info::<static_assert>`"), "{line}");
    }
}

/// Which of two equal assertions is which in the other image cannot be said, so
/// the class lists them by key.
#[test]
fn two_alike_assertions_stay_strict() {
    let _back_out = back_out::back_out();
    let t = "template <class T> struct Info {
  static_assert(T::bits < limit<T>::value, \"x\");
  static_assert(T::bits < limit<T>::value, \"x\");
};";
    for compiler in compilers() {
        let ran = Text { t, ..INFO }.run("alike", &compiler, "c++17", &[]);
        no_pair(&ran, &compiler, VALUE, ("refused.no_unit", 1));
    }
}

/// A name of the condition that depends on nothing is another entity after the
/// move, beside the set that gains the operator.
#[test]
fn assertion_that_changes_refuses() {
    let _back_out = back_out::back_out();
    let text = Text {
        w: "struct OS { static constexpr int bits = 3; };\nconstexpr int cap(long) { return 8; }",
        t: "template <class T> struct Info { static_assert(T::bits < sizeof(T) + cap(0), \"x\"); };",
        own: "enum Kind { A, B };\nbool operator<(Kind, acme::OS);\nconstexpr int cap(int) { return 9; }",
        ..INFO
    };
    for compiler in compilers() {
        let ran = text.run("changes", &compiler, "c++17", &[]);
        no_pair(&ran, &compiler, VALUE, UNEQUAL);
    }
}
/// The operator that moves in is the better match in the instantiation: it
/// says `false`, or is `constexpr` and says `true` as the other did.
#[test]
fn assertion_whose_selected_operator_changes_refuses() {
    let _back_out = back_out::back_out();
    let w = "struct OS { constexpr OS() {} };
struct Any { constexpr Any(OS) {} };
constexpr bool operator<(Any, Any) { return true; }";
    let t = "template <class T> struct Info { static_assert(T() < T(), \"x\"); };";
    let main = "int main() { return sizeof(acme::Info<acme::OS>) + 1; }";
    for compiler in compilers() {
        for says in ["false", "true"] {
            let own = format!("constexpr bool operator<(acme::OS, acme::OS) {{ return {says}; }}");
            let own = String::leak(own);
            let text = Text { w, t, own, main, policy: "" };
            let ran = text.run(&format!("selected-{says}"), &compiler, "c++17", &[]);
            assert_eq!(ran.patch, "", "{}", ran.at);
            assert_eq!(counter(&ran, "assertion_pairs"), 0, "{}", ran.at);
            assert_eq!(value(&compiler, "c++17", &ran.root.join("src"), "-O0"), 2, "{}", ran.at);
        }
    }
}

/// A member of the class names another function too. In the key of the member
/// that is a change of the class, which is then no row of sets alone. In the
/// type of a data member it is a row of its own, and that row refuses.
#[test]
fn class_with_another_changed_member_refuses() {
    let _back_out = back_out::back_out();
    let w = "struct OS { static constexpr int bits = 3; };
template <class T> struct limit { static constexpr int value = 8; };
constexpr int cap(long) { return 8; }";
    let own = "enum Kind { A, B };
bool operator<(Kind, acme::OS);
constexpr int cap(int) { return 9; }";
    for compiler in compilers() {
        let t = "template <class T> struct Info {
  static_assert(T::bits < limit<T>::value, \"x\");
  void take(char (&)[cap(0)]);
};";
        let ran = Text { w, t, own, ..INFO }.run("member", &compiler, "c++17", &[]);
        no_pair(&ran, &compiler, VALUE, UNEQUAL);

        let t = "template <class T> struct Info {
  static_assert(T::bits < limit<T>::value, \"x\");
  char room[cap(0)];
};";
        let ran = Text { w, t, own, ..INFO }.run("data-member", &compiler, "c++17", &[]);
        assert_eq!(ran.patch, "", "{}", ran.at);
        let (counters, findings) = judged(&ran, "/m.cpp");
        assert_eq!(counters.get("assertion_pairs"), Some(&1), "{}: {counters:?}", ran.at);
        let room = (FindingKind::Changed, "acme::Info::room".to_owned());
        assert!(findings.contains(&room), "{}: {findings:?}", ran.at);
        for list in ["emitted", "unconfirmed"] {
            assert!(rows(&ran.summary, list).is_empty(), "{}: {}", ran.at, ran.said);
        }
        assert_eq!(value(&compiler, "c++17", &ran.root.join("src"), "-O0"), 9, "{}", ran.at);
    }
}

#[test]
fn two_assertions_of_one_class_pair_separately() {
    let t = "template <class T> struct Info {
  static_assert(T::bits < limit<T>::value, \"x\");
  static_assert(limit<T>::value < 100 * T::bits, \"y\");
};";
    for compiler in compilers() {
        let ran = Text { t, ..INFO }.run("two", &compiler, "c++17", &[]);
        released_pairs(&ran, &compiler, VALUE, "site_is_a_class", 2);
    }
}

/// §4: no reader instantiates the class. Both rows are released and listed, and
/// the option holds them.
#[test]
fn assertion_nobody_instantiates_is_listed() {
    let _back_out = back_out::back_out();
    let main = "bool legacy::operator<(legacy::Kind, acme::OS) { return true; }
int main() { return 1 + (legacy::A < acme::OS()); }";
    let text = Text { main, ..INFO };
    for compiler in compilers() {
        let ran = text.run("nobody", &compiler, "c++17", &[]);
        released_pairs(&ran, &compiler, VALUE, "compiled_by_no_reader", 1);
        let held = text.run("nobody-held", &compiler, "c++17", &[HOLD]);
        left_out(&held, "--hold-unseen-rows: 2 row(s) that differ are not wholly in code");
        assert_eq!(counter(&held, "assertion_pairs"), 1, "{}", held.at);
    }
}

/// What `emit(OS(), 0)` finds, for the assertions of [`PLACES`].
const EMIT: &str = "struct OS { };\nconstexpr int emit(OS, long) { return 1; }";
/// What moves in: `tell`, which is compiled, and an `emit` that the call does
/// not select, or selects.
const NOT_SELECTED: &str = "struct K { };\nint tell(K);\nconstexpr int emit(K, int) { return 2; }";
const SELECTED: &str =
    "struct K { };\nint tell(K);\nconstexpr int emit(acme::OS, int) { return 2; }";

/// `main` and the mover that it does not call.
macro_rules! with_tell {
    ($main:literal) => {
        concat!("int legacy::tell(legacy::K) { return 1; }\n", $main)
    };
}

/// Places of an assertion that calls a function found by its argument: a name,
/// the header, `main`, and the class of the one row of its function where no
/// class lists it. Each program returns 1.
const PLACES: [(&str, &str, &str, Option<&str>); 9] = [
    (
        "call",
        "template <class T> struct Info { static_assert(emit(T(), 0) < 9, \"x\"); };",
        with_tell!("int main() { return sizeof(acme::Info<acme::OS>); }"),
        None,
    ),
    (
        "unevaluated",
        "template <class T> struct Info { static_assert(sizeof(emit(T(), 0)) < 9, \"x\"); };",
        with_tell!("int main() { return sizeof(acme::Info<acme::OS>); }"),
        None,
    ),
    (
        "fold",
        "template <class... T> struct Info {
  static_assert((emit(T(), 0) + ... + 0) < 9, \"x\");
};",
        with_tell!("int main() { return sizeof(acme::Info<acme::OS>); }"),
        None,
    ),
    (
        "nested-class",
        "template <class T> struct Info {
  struct In { static_assert(emit(T(), 0) < 9, \"x\"); };
  In in;
};",
        with_tell!("int main() { return sizeof(acme::Info<acme::OS>); }"),
        None,
    ),
    (
        "member-template",
        "struct Info {
  template <class T> struct In { static_assert(emit(T(), 0) < 9, \"x\"); };
};",
        with_tell!("int main() { return sizeof(acme::Info::In<acme::OS>); }"),
        None,
    ),
    (
        "base",
        "template <class T> struct Base { static_assert(emit(T(), 0) < 9, \"x\"); };
template <class T> struct Info : Base<T> { };",
        with_tell!("int main() { return sizeof(acme::Info<acme::OS>); }"),
        None,
    ),
    (
        "partial-specialization",
        "template <class T> struct Info { };
template <class T> struct Info<T *> { static_assert(emit(T(), 0) < 9, \"x\"); };",
        with_tell!("int main() { return sizeof(acme::Info<acme::OS *>); }"),
        None,
    ),
    (
        "local-class",
        "template <class T> int f(T) {
  struct L { static_assert(emit(T(), 0) < 9, \"x\"); };
  return sizeof(L);
}",
        with_tell!("int main() { return acme::f(acme::OS()); }"),
        Some("not_known_compiled"),
    ),
    (
        "function",
        "template <class T> int f(T) { static_assert(emit(T(), 0) < 9, \"x\"); return 1; }",
        with_tell!("int main() { return acme::f(acme::OS()); }"),
        Some("not_known_compiled"),
    ),
];

/// Wrong programs: the condition calls the function that moves in. It holds all
/// the same, and verify refuses by the selection, wherever the assertion is.
#[test]
fn assertion_that_selects_another_function_refuses() {
    let _back_out = back_out::back_out();
    let compiler = clang();
    for (tag, t, main, _) in PLACES {
        let text = Text { w: EMIT, t, own: SELECTED, main, policy: "" };
        let ran = text.run(&format!("place-{tag}"), &compiler, "c++17", &[]);
        no_pair(&ran, &compiler, 1, UNEQUAL);
    }
}

/// The same places with a function that is not selected. An assertion that a
/// class lists is one row, at that class; one in a function or a local class is
/// a part of the function's own row, and no pair.
#[test]
fn assertion_with_a_larger_set_is_released_where_it_is() {
    let compiler = clang();
    for (tag, t, main, function) in PLACES {
        let text = Text { w: EMIT, t, own: NOT_SELECTED, main, policy: "" };
        let ran = text.run(&format!("place-same-{tag}"), &compiler, "c++17", &[]);
        if let Some(class) = function {
            released(&ran, &compiler, "c++17", 1, class);
            assert_eq!(counter(&ran, "assertion_pairs"), 0, "{}", ran.at);
        } else {
            released_pairs(&ran, &compiler, 1, "site_is_a_class", 1);
        }
    }
}

/// A wrong program: the condition is false after the move. The reader does not
/// parse, and nothing is published.
#[test]
fn condition_that_flips_refuses() {
    let _back_out = back_out::back_out();
    let t = "template <class T> struct Info { static_assert(emit(T(), 0) == 1, \"x\"); };";
    let main = with_tell!("int main() { return sizeof(acme::Info<acme::OS>); }");
    for compiler in compilers() {
        let text = Text { w: EMIT, t, own: SELECTED, main, policy: "" };
        let ran = text.run("flips", &compiler, "c++17", &[]);
        assert_eq!(ran.patch, "", "{}", ran.at);
        let stdout = fs::read_to_string(ran.root.join("stdout")).unwrap();
        let why = format!("first rejected {}/src/m.cpp: diagnostic: ", ran.root.display());
        let line = stdout.lines().find_map(|l| l.split_once(&why)).unwrap_or_default().1;
        assert!(line.contains("static assertion failed"), "{}: {stdout}", ran.at);
        assert_eq!(value(&compiler, "c++17", &ran.root.join("src"), "-O0"), 1, "{}", ran.at);
    }
}

/// An assertion on the call of a generic lambda is undecided in both images,
/// at namespace scope and in a class: it is no pair. If the lambda selects what it
/// did, all that verify has is equal, the code is equal, and no row is listed as one
/// that differs. If it selects another function, the row is undecided and differs all
/// the same, and equal code does not accept it (WP-908), although the condition
/// holds in both images.
#[test]
fn assertion_on_a_generic_lambda_is_no_pair() {
    let _back_out = back_out::back_out();
    let main = with_tell!("int main() { return sizeof(acme::Info); }");
    let compiler = clang();
    let undecided = [FindingKind::Indeterminate, FindingKind::DerivedIndeterminate];
    for (tag, t) in [
        (
            "namespace",
            "static_assert([](auto t) { return emit(t, 0); }(OS()) < 9, \"x\");
struct Info { };",
        ),
        (
            "class",
            "struct Info { static_assert([](auto t) { return emit(t, 0); }(OS()) < 9, \"x\"); };",
        ),
    ] {
        let run = |own, what: &str| {
            let text = Text { w: EMIT, t, own, main, policy: "" };
            let ran = text.run(&format!("lambda-{what}-{tag}"), &compiler, "c++17", &[]);
            let (counters, findings) = judged(&ran, "/m.cpp");
            assert!(
                findings.iter().all(|(k, _)| undecided.contains(k)),
                "{}: {findings:?}",
                ran.at
            );
            assert_eq!(counters.get("assertion_pairs"), None, "{}: {counters:?}", ran.at);
            (ran, counters.get("found_differs").copied())
        };
        let (ran, found) = run(NOT_SELECTED, "same");
        moved(&ran, &compiler, "c++17", [1, 1]);
        assert_eq!(found, Some(0), "{}", ran.at);
        let [reader] = rows(&ran.summary, "emitted") else { panic!("{}: {}", ran.at, ran.said) };
        let differing = rows(get_field(reader, "undecided").unwrap(), "differing");
        assert!(differing.is_empty(), "{}: {differing:?}", ran.at);

        let (ran, found) = run(SELECTED, "other");
        assert_eq!(ran.patch, "", "{}", ran.at);
        assert_eq!(found, Some(1), "{}", ran.at);
        let [reader] = rows(&ran.summary, "unconfirmed") else {
            panic!("{}: {}", ran.at, ran.said)
        };
        let why = get_str(reader, "reason").unwrap();
        assert!(why.contains(FOUND), "{}: {why}", ran.at);
    }
}
