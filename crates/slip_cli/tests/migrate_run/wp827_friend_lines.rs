//! WP-827. A friend line that names a class, or a function with a declaration of
//! its own at namespace scope, ties the class and the friend to one side. With the
//! trial switch `SLIP_TRIAL_FRIEND_LINES=1` it does not: the judge decides about an
//! image that parts the two. Each program states its end with the switch off beside
//! the one with the switch on. The switch has an effect only with `--judged-control`,
//! which every run here has unless it says otherwise. The values are checked in
//! `same_value`: Clang and
//! GCC build and run the sources and the published image.
use super::one_pass::ONE_PASS;
use super::wp438_judge::run_switched;
use super::wp463_ladders::{report, rows};
use super::wp636_stays::{causes, control, same_value};
use super::*;

struct Program<'a> {
    name: &'a str,
    main: &'a str,
    files: &'a [(&'a str, &'a str)],
    policy: &'a str,
    value: i32,
}

/// The end of a run: what stays, and why the judge held something back.
#[derive(Debug, PartialEq, Eq)]
struct End<'a> {
    stay: &'a [&'a str],
    causes: &'a [&'a str],
    /// How many judgments each plan took.
    plans: &'a [u64],
    /// The readers whose image is published though verify does not confirm it: an
    /// entity that is to stay is no longer there (`stale`).
    stale: &'a [&'a str],
}

/// Runs the program with the switch as given: its root, output and summary.
fn run(p: &Program<'_>, switch: Option<&str>) -> (case_scratch::Scratch, String, Value) {
    let root = test_root(&format!("wp827-{}-{}", p.name, switch.unwrap_or("off")));
    let (code, said, summary) =
        run_switched(&root, "40", p.main, p.policy, p.files, (ONE_PASS, "c++20"), |_| {}, switch);
    assert_eq!(code, 0, "{} {switch:?}: {said}", p.name);
    (root, said, summary)
}

/// Compares the end of the program with the switch as given. Returns the patch.
fn ends(p: &Program<'_>, switch: Option<&str>, end: &End<'_>) -> String {
    let tag = format!("{} {switch:?}", p.name);
    let (root, said, summary) = run(p, switch);
    let census = rows(summary.get("stayer_census").unwrap(), "rows").iter();
    let mut stay: Vec<_> = census.map(|r| get_str(r, "name").unwrap()).collect();
    stay.sort_unstable();
    assert_eq!(stay, end.stay, "{tag}: {said}");
    assert_eq!(causes(&root, &summary), end.causes, "{tag}: {said}");
    let control = control(&summary);
    let plans = rows(control, "stays").iter().chain([control]);
    let plans: Vec<_> = plans.map(|p| get_u64(p, "judgments").unwrap()).collect();
    assert_eq!(plans, end.plans, "{tag}: {said}");
    let last = rows(&summary, "rounds").last().unwrap();
    let stale = rows(last.get("publication").unwrap(), "published_not_verified").iter();
    let mut stale: Vec<_> = stale
        .map(|row| {
            let reasons = rows(row, "reasons");
            assert!(matches!(reasons, [why] if why.as_str() == Some("stale")), "{tag}: {row:?}");
            get_str(row, "main").unwrap().rsplit('/').next().unwrap()
        })
        .collect();
    stale.sort_unstable();
    assert_eq!(stale, end.stale, "{tag}: {said}");
    same_value("c++20", &root, &summary, p.value);
    fs::read_to_string(root.join("final.patch")).unwrap_or_default()
}

const A: &str = "#pragma once\nnamespace legacy { class A { friend class W; int n = 1; public: int get() const { return n; } }; }\n";
const B: &str = "#pragma once\nnamespace legacy { class B { friend class W; int n = 2; public: int get() const { return n; } }; }\n";
const C: &str = "#pragma once\nnamespace legacy { class C { friend class W; int n = 3; public: int get() const { return n; } }; }\n";
const USE_A: &str = "#include \"a.h\"\nint use_a() { legacy::A x; return x.get(); }\n";
const USE_B: &str = "#include \"b.h\"\nint use_b() { legacy::B x; return x.get(); }\n";
const USE_C: &str = "#include \"c.h\"\nint use_c() { legacy::C x; return x.get(); }\n";
const HUB: [(&str, &str); 6] =
    [("a.h", A), ("b.h", B), ("c.h", C), ("a.cpp", USE_A), ("b.cpp", USE_B), ("c.cpp", USE_C)];
const HUB_MAIN: &str = "int use_a(); int use_b(); int use_c();\n\
                        int main() { return use_a() + use_b() + use_c() + 1; }\n";

const fn stay<'a>(stay: &'a [&'a str]) -> End<'a> {
    End { stay, causes: &[], plans: &[1], stale: &[] }
}

/// Three classes name a class that no file defines. One of them stays by policy.
/// The two others move, and the value is kept. Each moved line names the class of
/// the new namespace, the line that stays names the old one: the class that they
/// declare has no text of its own, and it counts as one that stays.
#[test]
fn wp827_a_named_class_that_no_file_defines_holds_no_other_class() {
    let _back_out = one_pass::back_out_by_compiler();
    let p =
        Program { name: "hub", main: HUB_MAIN, files: &HUB, policy: "stay legacy::A\n", value: 7 };
    let all = ["legacy::A", "legacy::B", "legacy::C", "legacy::W"];
    for off in [None, Some("0")] {
        assert_eq!(ends(&p, off, &stay(&all)), "");
    }
    let split = End {
        stay: &["legacy::A", "legacy::W"],
        causes: &["split: legacy::W"],
        plans: &[1, 1],
        stale: &["b.cpp", "c.cpp"],
    };
    let patch = ends(&p, Some("1"), &split);
    assert!(patch.contains("+namespace acme { class B { friend class W;"), "{patch}");
    assert!(patch.contains("+namespace acme { class C { friend class W;"), "{patch}");
    assert!(!patch.contains("a.h"), "{patch}");
}

/// Nothing is held, so the switch changes nothing. The class that only friend lines
/// declare is no member of an opening. It moves with the lines, and the last check of
/// the writes finds it.
#[test]
fn wp827_a_class_that_only_friend_lines_declare_moves_with_them() {
    let p = Program { name: "all-move", main: HUB_MAIN, files: &HUB, policy: "", value: 7 };
    let off = ends(&p, None, &stay(&[]));
    assert!(off.contains("+namespace acme { class A { friend class W;"), "{off}");
    assert_eq!(ends(&p, Some("1"), &stay(&[])), off);
}

/// The class has a definition in another file, which the same reader reads after the
/// line. It is not recorded as a class without an opening, so no row says that it moved
/// without a write.
#[test]
fn wp827_a_class_defined_after_the_line_has_a_write_of_its_own() {
    let p = Program {
        name: "defined-after",
        main: "#include \"w.h\"\nint main() { return legacy::W::read(legacy::B()) + 5; }\n",
        files: &[
            ("b.h", B),
            (
                "w.h",
                "#pragma once\n#include \"b.h\"\nnamespace legacy { class W { public:\n\
                 static int read(const B &b) { return b.n; } }; }\n",
            ),
        ],
        policy: "",
        value: 7,
    };
    for switch in [None, Some("1")] {
        let (root, said, summary) = run(&p, switch);
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{switch:?}: {said}");
        let unwritten = rows(report(&summary), "moved_without_span");
        assert!(unwritten.is_empty(), "{switch:?}: {unwritten:?}");
        same_value("c++20", &root, &summary, 7);
    }
}

const W: &str = "#pragma once\n#include \"b.h\"\n\
                 namespace legacy { class W { public: static int read(const B &b); }; }\n";
const USE_W: &str = "#include \"w.h\"\nint legacy::W::read(const legacy::B &b) { return b.n; }\n\
                     int use_w() { return legacy::W::read(legacy::B()); }\n";
const REAL_MAIN: &str = "int use_a(); int use_b(); int use_c(); int use_w();\n\
                         int main() { return use_a() + use_b() + use_c() + use_w() - 1; }\n";

/// The class is defined, stays by policy, and reads a private member of `B`. The
/// image in which `B` moved does not compile where it is read. It is never
/// published: `B` stays in the next plan, and the two others move.
#[test]
fn wp827_a_named_class_that_reads_a_private_member_holds_the_class() {
    let _back_out = one_pass::back_out_by_compiler();
    let files: Vec<_> = HUB.into_iter().chain([("w.h", W), ("w.cpp", USE_W)]).collect();
    let p = Program {
        name: "real-access",
        main: REAL_MAIN,
        files: &files,
        policy: "stay legacy::W\n",
        value: 7,
    };
    ends(&p, None, &stay(&["legacy::A", "legacy::B", "legacy::C", "legacy::W"]));
    let on = End {
        stay: &["legacy::B", "legacy::W"],
        causes: &["diagnostic: 'n' is a private member of 'B': all that w.cpp reads: legacy::B"],
        plans: &[2, 1],
        stale: &["a.cpp", "c.cpp"],
    };
    let patch = ends(&p, Some("1"), &on);
    assert!(!patch.contains("b.h") && !patch.contains("w.cpp"), "{patch}");
    let p = Program { name: "real-access-all-move", policy: "", ..p };
    let off = ends(&p, None, &stay(&[]));
    assert_eq!(ends(&p, Some("1"), &stay(&[])), off);
}

/// A constraint asks for the access, so no image fails to compile: with the friend
/// line of the moved class naming another class, `read` would return 9 for 5. The
/// judge finds the change.
#[test]
fn wp827_a_lost_access_without_an_error_is_refused() {
    let _back_out = one_pass::back_out_by_compiler();
    let p = Program {
        name: "asked-access",
        main: "#include \"b.h\"\nint use_w();\nint main() { legacy::B b; return use_w() + b.get(); }\n",
        files: &[
            ("b.h", B),
            (
                "w.cpp",
                "#include \"b.h\"\nnamespace legacy { class W { public:\n\
                 template <class T> static int read(const T &b) {\n\
                 if constexpr (requires { b.n; }) return 5; else return 9; } }; }\n\
                 int use_w() { return legacy::W::read(legacy::B()); }\n",
            ),
        ],
        policy: "stay legacy::W\n",
        value: 7,
    };
    let both = ["legacy::B", "legacy::W"];
    ends(&p, None, &stay(&both));
    let on = End {
        stay: &both,
        causes: &["finding: DerivedChanged: all that w.cpp reads: legacy::B"],
        plans: &[2, 1],
        stale: &[],
    };
    assert_eq!(ends(&p, Some("1"), &on), "");
    // A declaration before the line: Slip writes the qualified name there, and the
    // class keeps its friend.
    let b = B.replace("legacy { class B", "legacy { class W; class B");
    let p = Program { name: "asked-access-declared", files: &[("b.h", &b), p.files[1]], ..p };
    ends(&p, None, &stay(&both));
    let patch = ends(&p, Some("1"), &stay(&["legacy::W"]));
    assert!(patch.contains("friend class ::legacy::W;"), "{patch}");
}

/// `friend struct Info<Num>;` in `Num`, which stays by policy. The specialisation is
/// tied to its primary template, which is a tie of the hard kind, and so are the
/// others. With the switch off all of them stay with `Num`, on it all of them move.
#[test]
fn wp827_a_named_specialisation_holds_no_primary_template() {
    let p = Program {
        name: "specialisation",
        main: "#include \"num.h\"\nint use_p();\n\
               int main() { return use_p() + legacy::Info<legacy::Num>::of({}); }\n",
        files: &[
            (
                "info.h",
                "#pragma once\nnamespace legacy {\n\
                 template <class T> struct Info { static int of(const T &) { return 0; } };\n\
                 struct P1 { int v = 1; }; struct P2 { int v = 2; }; struct P3 { int v = 2; };\n\
                 template <> struct Info<P1> { static int of(const P1 &p) { return p.v; } };\n\
                 template <> struct Info<P2> { static int of(const P2 &p) { return p.v; } };\n\
                 template <> struct Info<P3> { static int of(const P3 &p) { return p.v; } };\n}\n",
            ),
            (
                "num.h",
                "#pragma once\n#include \"info.h\"\nnamespace legacy {\n\
                 class Num { friend struct Info<Num>; int n = 2; };\n\
                 template <> struct Info<Num> { static int of(const Num &x) { return x.n; } };\n}\n",
            ),
            (
                "p.cpp",
                "#include \"info.h\"\nint use_p() { return legacy::Info<legacy::P1>::of({}) +\n\
                 legacy::Info<legacy::P2>::of({}) + legacy::Info<legacy::P3>::of({}); }\n",
            ),
        ],
        policy: "stay legacy::Num\n",
        value: 7,
    };
    let off = [
        "legacy::Info",
        "legacy::Info<legacy::Num>",
        "legacy::Info<legacy::P1>",
        "legacy::Info<legacy::P2>",
        "legacy::Info<legacy::P3>",
        "legacy::Num",
    ];
    ends(&p, None, &stay(&off));
    let patch = ends(&p, Some("1"), &stay(&["legacy::Num"]));
    assert!(patch.contains("friend struct ::acme::Info<Num>;"), "{patch}");
}

/// A function that is declared at namespace scope before the class names it. It stays
/// by policy. With the switch the class moves, and Slip writes the qualified name in
/// the friend line, so the definition reads the member as before.
#[test]
fn wp827_a_function_declared_before_holds_no_class() {
    let p = Program {
        name: "declared-function",
        main: "#include \"n.h\"\nint main() { legacy::Num n; return legacy::hash_value(n); }\n",
        files: &[
            (
                "n.h",
                "#pragma once\nnamespace legacy {\nclass Num;\nint hash_value(const Num &);\n\
                 class Num { friend int hash_value(const Num &); int v = 7; };\n}\n",
            ),
            (
                "n.cpp",
                "#include \"n.h\"\nint legacy::hash_value(const legacy::Num &n) { return n.v; }\n",
            ),
        ],
        policy: "stay legacy::hash_value(const legacy::Num &)\n",
        value: 7,
    };
    let function = "legacy::hash_value(const legacy::Num &)";
    ends(&p, None, &stay(&["legacy::Num", function]));
    let patch = ends(&p, Some("1"), &stay(&[function]));
    assert!(patch.contains("friend int ::legacy::hash_value(const Num &);"), "{patch}");
}

/// A friend that the class defines, and a friend function that the class's line
/// declares first: whichever of the two stays, the other stays too, with the switch
/// off and on.
#[test]
fn wp827_a_hidden_friend_function_stays_with_its_class() {
    let files = [
        (
            "p.h",
            "#pragma once\nnamespace legacy {\n\
             class P { friend bool operator==(const P &a, const P &b) { return a.n == b.n; } int n = 3; };\n\
             class Q { friend int peek(const Q &); int n = 4; };\n}\n",
        ),
        ("q.cpp", "#include \"p.h\"\nnamespace legacy { int peek(const Q &q) { return q.n; } }\n"),
    ];
    let main = "#include \"p.h\"\nint main() { legacy::P a, b; legacy::Q q; return (a == b) + peek(q) + 2; }\n";
    let equal = "legacy::operator==(const legacy::P &, const legacy::P &)";
    let peek = "legacy::peek(const legacy::Q &)";
    let first = ["legacy::P", equal];
    let second = ["legacy::Q", peek];
    let cases = [
        ("hidden-class", first[0], first),
        ("hidden-friend", first[1], first),
        ("first-class", second[0], second),
        ("first-friend", second[1], second),
    ];
    for (name, held, stays) in cases {
        let policy = format!("stay {held}\n");
        let p = Program { name, main, files: &files, policy: &policy, value: 7 };
        let off = ends(&p, None, &stay(&stays));
        assert!(off.contains("acme"), "{off}");
        assert_eq!(ends(&p, Some("1"), &stay(&stays)), off, "{name}");
    }
}

/// A limit: one reader has a friend line that moves and one that stays. The class that
/// only the two lines declare is one class before and two after, and the judge cannot
/// decide about that reader. So the other class stays too, as with the switch off. If
/// nothing is held, all move.
#[test]
fn wp827_limit_one_reader_of_a_moved_and_a_staying_line_is_undecided() {
    let _back_out = one_pass::back_out_by_compiler();
    let files = [("a.h", A), ("b.h", B)];
    let p = Program {
        name: "one-reader",
        main: "#include \"a.h\"\n#include \"b.h\"\n\
               int main() { legacy::A a; legacy::B b; return a.get() + b.get() + 4; }\n",
        files: &files,
        policy: "stay legacy::A\n",
        value: 7,
    };
    let all = ["legacy::A", "legacy::B", "legacy::W"];
    ends(&p, None, &stay(&all));
    let on = End {
        stay: &all,
        causes: &["split: legacy::W", "unverified: Indeterminate: all that m.cpp reads: legacy::B"],
        plans: &[1, 1, 1],
        stale: &[],
    };
    assert_eq!(ends(&p, Some("1"), &on), "");
    let p = Program { name: "one-reader-all-move", policy: "", ..p };
    let off = ends(&p, None, &stay(&[]));
    assert_eq!(ends(&p, Some("1"), &stay(&[])), off);
}

/// A limit: `stay legacy::W`, and only friend lines declare `W`. With the switch off the
/// class with the line stays too. With the switch on the class moves, and its line then
/// declares `W` in the new namespace, so the policy entry is not achieved. The run does
/// not hide that: the reader is published and not verified. A judge that refuses such an
/// image would also refuse the one in which `B` and `C` move and `A` stays.
#[test]
fn wp827_limit_a_policy_does_not_hold_a_class_that_only_friend_lines_declare() {
    // digest unknown, "order of declarations changed": see WP-1064.
    let _judge = one_pass::by_compiler();
    let p = Program {
        name: "held-by-policy",
        main: "#include \"b.h\"\nint main() { legacy::B b; return b.get() + 5; }\n",
        files: &[("b.h", B)],
        policy: "stay legacy::W\n",
        value: 7,
    };
    assert_eq!(ends(&p, None, &stay(&["legacy::B", "legacy::W"])), "");
    let patch = ends(&p, Some("1"), &End { stale: &["m.cpp"], ..stay(&[]) });
    assert!(patch.contains("+namespace acme { class B { friend class W;"), "{patch}");
    // With a declaration before the line the entry holds the class: Slip writes the
    // qualified name in the line.
    let b = B.replace("legacy { class B", "legacy { class W; class B");
    let declared = Program { name: "held-by-policy-declared", files: &[("b.h", &b)], ..p };
    let patch = ends(&declared, Some("1"), &stay(&["legacy::W"]));
    assert!(patch.contains("friend class ::legacy::W;"), "{patch}");
    for (p, switch, achieved) in [(&p, None, 1), (&p, Some("1"), 0), (&declared, Some("1"), 1)] {
        let (_root, said, summary) = run(p, switch);
        let entry = &rows(&summary, "policy")[0];
        assert_eq!(get_u64(entry, "achieved"), Some(achieved), "{} {switch:?}: {said}", p.name);
    }
}

/// A limit: the line of the class that moves is the first declaration of `W`, and the
/// class with the second line stays. The first image has `friend class ::acme::W;` in
/// the second line. A class that only a friend line declares is not found by its
/// qualified name, so that image does not compile, and the judge rejects it. In the end
/// all stays, as with the switch off.
#[test]
fn wp827_limit_a_qualified_name_does_not_find_a_class_that_a_friend_line_declares() {
    let _back_out = one_pass::back_out_by_compiler();
    let p = Program {
        name: "second-line-stays",
        main: "namespace legacy {\nclass A { friend class W; int n = 1; };\n\
               class B { friend class W; int n = 2; };\n\
               class W { public: static int read(const A &a, const B &b) { return a.n + b.n; } };\n\
               }\nint main() { return legacy::W::read({}, {}) + 4; }\n",
        files: &[],
        policy: "stay legacy::B\n",
        value: 7,
    };
    let all = ["legacy::A", "legacy::B", "legacy::W"];
    ends(&p, None, &stay(&all));
    let (_root, said, summary) = run(&p, Some("1"));
    let first = format!("{:?}", rows(control(&summary), "stays")[0]);
    assert!(first.contains("no class named 'W' in namespace 'acme'"), "{first}: {said}");
    let on = End {
        stay: &all,
        causes: &[
            "diagnostic: legacy::W",
            "diagnostic: 'n' is a private member of 'A': all of m.cpp: legacy::A",
        ],
        plans: &[1, 2, 1],
        stale: &[],
    };
    assert_eq!(ends(&p, Some("1"), &on), "");
}

/// The names of the blobs in the store of a run, which are the digests of their bytes.
fn blobs(root: &Path) -> std::collections::BTreeSet<OsString> {
    fs::read_dir(root.join("store/blobs")).unwrap().map(|e| e.unwrap().file_name()).collect()
}

/// Runs the program in one directory with the switch off and on, with `options`. Each run
/// ends with status 0 and a published image that keeps the value. Returns whether the two
/// stores hold the same blobs, facts included, and the patches.
fn off_and_on(p: &Program<'_>, options: &[&str]) -> (bool, [String; 2]) {
    let root = test_root(&format!("wp827-{}", p.name));
    let [off, on] = [None, Some("1")].map(|switch| {
        if switch.is_some() {
            fs::remove_dir_all(root.join("store")).unwrap();
            fs::remove_dir_all(root.join("image")).unwrap();
            fs::remove_file(root.join("final.patch")).unwrap();
        }
        let parse = (options, "c++20");
        let (code, said, summary) =
            run_switched(&root, "", p.main, p.policy, p.files, parse, |_| {}, switch);
        assert_eq!(code, 0, "{} {options:?} {switch:?}: {said}", p.name);
        same_value("c++20", &root, &summary, p.value);
        (blobs(&root), fs::read_to_string(root.join("final.patch")).unwrap())
    });
    (off.0 == on.0, [off.1, on.1])
}

const ONLY_LINE: Program<'static> = Program {
    name: "only-line",
    main: "#include \"a.h\"\nint main() { legacy::A a; return a.get() + 6; }\n",
    files: &[("a.h", A)],
    policy: "",
    value: 7,
};

/// No judge decides with the site ladders alone, so the switch has no effect there: the
/// facts and the patch are those without it.
#[test]
fn wp827_a_ladder_run_takes_a_class_that_only_a_friend_line_declares() {
    let name = "site-ladders";
    let (same_store, [off, on]) = off_and_on(&Program { name, ..ONLY_LINE }, &["--site-ladders"]);
    assert!(off.contains("+namespace acme { class A { friend class W;"), "{off}");
    assert_eq!(on, off);
    assert!(same_store, "the switch changed the store");
}

/// The same program with the judged control: the switch reaches the facts, and the patch is
/// the same because nothing is held.
#[test]
fn wp827_a_judged_run_takes_a_class_that_only_a_friend_line_declares() {
    let (same_store, [off, on]) = off_and_on(&ONLY_LINE, &["--judged-control"]);
    assert!(off.contains("+namespace acme { class A { friend class W;"), "{off}");
    assert_eq!(on, off);
    assert!(!same_store, "the switch did not reach the workers");
}

/// A limit, on main alike: a read-only file defines the friend, so the line in the owned
/// class is its only owned declaration, and no opening has it. The line finds a function
/// that is declared before and declares nothing itself. So the switch does not record the
/// function as one without an opening, and the run ends as it does with the switch off.
#[test]
fn wp827_limit_a_friend_function_of_a_read_only_file_ends_the_run() {
    let p = Program {
        name: "read-only-function",
        main: "#include \"a.h\"\nint main() { legacy::A a; return a.get() + legacy::f(a) + 6; }\n",
        files: &[
            (
                "dep/d.h",
                "#pragma once\nnamespace legacy { class A; inline int f(const A &) { return 0; } }\n",
            ),
            (
                "a.h",
                "#pragma once\n#include \"dep/d.h\"\nnamespace legacy { class A {\n\
                 friend int f(const A &); int n = 1; public: int get() const { return n; } }; }\n",
            ),
        ],
        policy: "",
        value: 7,
    };
    for switch in [None, Some("1")] {
        let root = test_root(&format!("wp827-{}-{}", p.name, switch.unwrap_or("off")));
        let options = (&["--judged-control"][..], "c++20");
        let (code, said, summary) =
            run_switched(&root, "40", p.main, p.policy, p.files, options, |_| {}, switch);
        assert_eq!(code, 1, "{switch:?}: {said}");
        // The run lists the file that has no plan, and publishes nothing (WP-992).
        assert_eq!(get_str(&summary, "stop_reason"), Some("conflicts"), "{switch:?}: {said}");
        assert_eq!(get_u64(&summary, "plan_gaps"), Some(1), "{switch:?}: {said}");
        let why = "unit legacy::f(const legacy::A &) under --from is declared in owned file";
        assert!(said.contains(why), "{switch:?}: {said}");
        same_value("c++20", &root, &summary, p.value);
    }
}

/// Runs a program in which the read-only `dep/d.h` defines `legacy::f` and the owned class
/// `A` names it in a friend line. With the switch off and on the run ends with status 0 and
/// no fold error. It has nothing to move, so it publishes no image.
fn read_only_function_does_not_end(name: &str, dep: &str, a: &str) {
    let p = Program {
        name,
        main: "#include \"a.h\"\nint main() { legacy::A a; return a.get() + 6; }\n",
        files: &[("dep/d.h", dep), ("a.h", a)],
        policy: "",
        value: 7,
    };
    for switch in [None, Some("1")] {
        let (root, said, summary) = run(&p, switch);
        assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"), "{switch:?}: {said}");
        same_value("c++20", &root, &summary, p.value);
    }
}

/// `spec/landed/migrate/WP-827.md`, "Limits": the run ends early only where the owned files
/// declare the function in friend lines alone. Here an owned file also declares it at
/// namespace scope.
#[test]
fn wp827_a_read_only_function_declared_again_does_not_end_the_run() {
    read_only_function_does_not_end(
        "declared-again",
        "#pragma once\nnamespace legacy { class A; inline int f(const A &) { return 0; } }\n",
        "#pragma once\n#include \"dep/d.h\"\nnamespace legacy { int f(const A &);\n\
         class A { friend int f(const A &); int n = 1; public: int get() const { return n; } }; }\n",
    );
}

/// The same bullet: the friend line comes before the read-only definition, so it does not
/// find the function declared before.
#[test]
fn wp827_a_friend_line_before_the_read_only_definition_does_not_end_the_run() {
    read_only_function_does_not_end(
        "friend-first",
        "#pragma once\nnamespace legacy { inline int f(const A &) { return 0; } }\n",
        "#pragma once\nnamespace legacy {\n\
         class A { friend int f(const A &); int n = 1; public: int get() const { return n; } }; }\n\
         #include \"dep/d.h\"\n",
    );
}
