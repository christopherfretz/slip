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
        let ran = Text { w, own, t, ..INFO }.run("member", &compiler, "c++17", &[]);
        no_pair(&ran, &compiler, VALUE, UNEQUAL);

        let t = "template <class T> struct Info {
  static_assert(T::bits < limit<T>::value, \"x\");
  char room[cap(0)];
};";
        let ran = Text { w, own, t, ..INFO }.run("data-member", &compiler, "c++17", &[]);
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

#[test]
fn zz_probe() {
    let compiler = clang();
    let adl = "template <class T> struct Info { static_assert(emit(T(), 0) < 9, \"x\"); };";
    let nested = "template <class T> struct Info { struct In { static_assert(emit(T(), 0) < 9, \"x\"); }; In in; };";
    let member = "struct Info { template <class T> struct In { static_assert(emit(T(), 0) < 9, \"x\"); }; };";
    let partial = "template <class T> struct Info { };
template <class T> struct Info<T *> { static_assert(emit(T(), 0) < 9, \"x\"); };";
    let local = "template <class T> int f(T) { struct L { static_assert(emit(T(), 0) < 9, \"x\"); }; return sizeof(L); }";
    let body = "template <class T> int f(T) { static_assert(emit(T(), 0) < 9, \"x\"); return 1; }";
    let lambda =
        "static_assert([](auto t) { return emit(t, 0); }(OS()) < 9, \"x\");\nstruct Info { };";
    let inlam =
        "struct Info { static_assert([](auto t) { return emit(t, 0); }(OS()) < 9, \"x\"); };";
    let fold = "template <class... T> struct Info { static_assert((emit(T(), 0) + ... + 0) < 9, \"x\"); };";
    let sized =
        "template <class T> struct Info { static_assert(sizeof(emit(T(), 0)) < 9, \"x\"); };";
    let flips = "template <class T> struct Info { static_assert(emit(T(), 0) == 1, \"x\"); };";
    let bases = "template <class T> struct Base { static_assert(emit(T(), 0) < 9, \"x\"); };
template <class T> struct Info : Base<T> { };";
    let obj = "int main() { return sizeof(acme::Info<acme::OS>); }";
    let plain = "int main() { return sizeof(acme::Info); }";
    let call = "int main() { return acme::f(acme::OS()); }";
    let programs = [
        ("adl", adl, obj),
        ("sized", sized, obj),
        ("fold", fold, obj),
        ("flips", flips, obj),
        ("nested", nested, obj),
        ("base", bases, obj),
        ("member", member, "int main() { return sizeof(acme::Info::In<acme::OS>); }"),
        ("partial", partial, "int main() { return sizeof(acme::Info<acme::OS *>); }"),
        ("local", local, call),
        ("body", body, call),
        ("namespace", lambda, plain),
        ("lambda", inlam, plain),
    ];
    for (tag, t, main) in programs {
        for (how, own) in [
            ("same", "struct K { };\nint tell(K);\nconstexpr int emit(K, int) { return 2; }"),
            ("chosen", "struct K { };\nint tell(K);\nconstexpr int emit(acme::OS, int) { return 2; }"),
        ] {
            let w = "struct OS { };\nconstexpr int emit(OS, long) { return 1; }";
            let main = String::leak(format!("int legacy::tell(legacy::K) {{ return 1; }}\n{main}"));
            let ran = Text { w, t, own, main, policy: "" }.run(
                &format!("zz-{tag}-{how}"),
                &compiler,
                "c++17",
                &[],
            );
            let (counters, findings) = judged(&ran, "/m.cpp");
            let stdout = fs::read_to_string(ran.root.join("stdout")).unwrap();
            eprintln!(
                "== {tag} {how}: published {}\n{counters:?}\n{findings:?}",
                !ran.patch.is_empty()
            );
            for line in stdout
                .lines()
                .filter(|l| l.contains("released") || l.contains("row(s)"))
            {
                eprintln!("   {line}");
            }
        }
    }
}
