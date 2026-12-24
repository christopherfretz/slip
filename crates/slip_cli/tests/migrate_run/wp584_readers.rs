//! WP-584. Which readers an image is rejected for, and by which rows. The
//! programs have no standard header. They give the same result as C++17, C++20
//! and C++23, and run as C++23.
use super::wp438_judge::run_with_standard;
use super::wp463_ladders::{report, rows};
use super::wp584_operators::judged_image;
use super::wp636_stays::{Then, first_answer, refused_by_gcc, rejection, stays};
use super::*;
use std::collections::BTreeMap;

const STANDARD: &str = "c++23";

struct Judged {
    root: case_scratch::Scratch,
    summary: Value,
    patch: String,
}

/// Runs the judged control. Sources and published image are built with
/// Clang, and both programs have to return 7.
fn judge(tag: &str, main: &str, extra: &[(&str, &str)]) -> Judged {
    judge_with_policy(tag, main, extra, "")
}

fn judge_with_policy(tag: &str, main: &str, extra: &[(&str, &str)], policy: &str) -> Judged {
    judge_within("40", tag, main, extra, policy)
}

fn judge_within(
    judge_rounds: &str,
    tag: &str,
    main: &str,
    extra: &[(&str, &str)],
    policy: &str,
) -> Judged {
    let root = test_root(&format!("wp584-{tag}"));
    let options = &["--judged-control"];
    let summary = run_with_standard(&root, judge_rounds, main, policy, extra, options, STANDARD);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let units = extra
        .iter()
        .map(|(path, _)| *path)
        .filter(|path| Path::new(path).extension().is_some_and(|e| e == "cpp"));
    let units: Vec<_> = units.chain(["m.cpp"]).map(|u| root.join("src").join(u)).collect();
    for image in [false, true] {
        if image && patch.is_empty() {
            continue;
        }
        let mut clang = oracle::oracle().link();
        clang.arg(format!("-std={STANDARD}")).args(&units);
        if image {
            clang.arg("-ivfsoverlay").arg(root.join("vfs.json"));
        }
        let out = clang.arg("-o").arg(root.join("prog")).output().unwrap();
        assert!(out.status.success(), "{tag}: {}", String::from_utf8_lossy(&out.stderr));
        let code = proc::program(root.join("prog")).status().unwrap().code();
        assert_eq!(code, Some(7), "{tag} image {image}: {patch}");
    }
    Judged { root, summary, patch }
}

/// What of [`LIBRARY`] can stay, after what the rejected files declare.
const REST: &str = "legacy::helper(); \
legacy::operator==(const legacy::Arg &, const legacy::Arg &); \
legacy::swap(legacy::Arg &, legacy::Arg &); legacy::swaps; legacy::text()";
/// The row and the stay of a file whose comparison of two `Arg` is lost.
const OPERANDS: &str = "invalid operands to binary expression ('legacy::Arg' and 'legacy::Arg')";

/// The first answer of a run that is rejected. It then ends as `then` says.
fn first(
    tag: &str,
    main: &str,
    extra: &[(&str, &str)],
    policy: &str,
    (stop, stays): (&str, &[&str]),
) -> Judged {
    first_answer(
        STANDARD,
        &Then { stop, stays, value: 7 },
        |run: &Judged| (&run.root, &run.summary),
        |rounds, mark| {
            judge_within(&rounds.to_string(), &format!("{tag}-{mark}"), main, extra, policy)
        },
    )
}

fn file_name(reader: &Value) -> &str {
    Path::new(get_str(reader, "main").unwrap()).file_name().unwrap().to_str().unwrap()
}

impl Judged {
    fn control(&self) -> &Value {
        report(&self.summary).get("judged_control").unwrap()
    }

    /// Why the image is not published.
    fn why(&self) -> &Value {
        self.control().get("unpublished").unwrap()
    }

    fn published(&self) {
        assert_eq!(get_str(&self.summary, "stop_reason"), Some("refusal_free"));
        assert!(!self.patch.is_empty());
        assert!(rows(self.control(), "unverified").iter().all(accepted), "{:?}", self.control());
    }

    /// The rows of each rejected reader: the reason, and the kind or the
    /// message of its evidence.
    fn rejected(&self) -> BTreeMap<&str, Vec<(&str, &str)>> {
        self.stopped("rejected")
    }

    /// The rows of each rejected reader, in a run that ends with `stop` and
    /// in which no unit stayed.
    fn stopped(&self, stop: &str) -> BTreeMap<&str, Vec<(&str, &str)>> {
        assert_eq!(get_str(&self.summary, "stop_reason"), Some(stop));
        assert!(stays(&self.summary).is_empty(), "{:?}", self.control());
        assert!(self.patch.is_empty(), "{}", self.patch);
        self.rows()
    }

    fn rows(&self) -> BTreeMap<&str, Vec<(&str, &str)>> {
        let row = |r| {
            let evidence = get_field(r, "evidence").unwrap();
            let text = get_str(evidence, "kind").or_else(|| get_str(evidence, "message"));
            (get_str(r, "reason").unwrap(), text.unwrap())
        };
        let readers = rows(self.why(), "readers");
        readers.iter().map(|r| (file_name(r), rows(r, "rows").iter().map(row).collect())).collect()
    }

    /// Why verify leaves the reader `m.cpp` `unverified`, and whether it is
    /// accepted.
    fn unverified(&self) -> (&str, bool) {
        let mut readers = rows(self.control(), "unverified").iter();
        let reader = readers.find(|r| file_name(r) == "m.cpp").unwrap();
        (get_str(reader, "reasons").unwrap(), accepted(reader))
    }
}

fn accepted(reader: &Value) -> bool {
    get_field(reader, "accepted") == Some(&Value::Bool(true))
}

/// A library of templates that use what their argument's namespace has.
const LIBRARY: &str = "#pragma once
#define CHECK(e) ((e) ? \"\" : #e)
namespace oth {
template <class T> void swap(T &a, T &b) { T t(a); a = b; b = t; }
template <class T> void iter_swap(T *a, T *b) { swap(*a, *b); }
template <class T> bool equal(T *a, T *b) { return *a == *b; }
}
namespace legacy {
struct Arg { int v = 0; void print() const; };
inline int swaps = 0;
inline void swap(Arg &a, Arg &b) { int t = a.v; a.v = b.v; b.v = t; ++swaps; }
inline bool operator==(const Arg &a, const Arg &b) { return a.v == b.v; }
inline int helper() { return 1; }
inline const char *text() { return CHECK(legacy::helper() == 1); }
}
";
/// `print` has no definition. It keeps the class where it is.
const PRINT: &str = " void print() const;";
const SHOW: &str = "void show(const Arg &a) { if (false) a.print(); }\n";

/// The library has a `swap` of its own, so the image builds and returns 50.
/// The one row is verify's `DerivedChanged`. No other rule sees it.
#[test]
fn wp584_a_swap_that_the_library_replaces_is_one_changed_row() {
    let main = format!(
        "#include \"r.h\"\nnamespace legacy {{\n{SHOW}\
         bool right() {{ Arg a, b; oth::iter_swap(&a, &b); return swaps == 1; }}\n}}\n\
         int main() {{ return legacy::right() ? 7 : 50; }}\n"
    );
    let moves = main.replace(SHOW, "");
    let library = LIBRARY.replace(PRINT, "");
    let stays = [
        "unverified: DerivedChanged: \
         all of m.cpp: legacy::right(); legacy::show(const legacy::Arg &)",
        &format!("unverified: DerivedChanged: all that m.cpp reads: {REST}"),
    ];
    let then = ("base_verified", &stays[..]);
    let split = first("swap-split", &main, &[("r.h", LIBRARY)], "", then);
    assert_eq!(rejection(split.why()), ["m.cpp: unverified: DerivedChanged"]);
    let wanted = BTreeMap::from([("m.cpp", vec![("unverified", "DerivedChanged")])]);
    assert_eq!(split.stopped("budget_exhausted"), wanted);
    let c = split.control();
    assert_eq!(rows(c, "stopped_by_verify_alone").len(), 1, "{c:?}");
    judge("swap-together", &moves, &[("r.h", &library)]).published();
}

/// `b.cpp` does not build after the move, so nobody answers for its reading
/// of the shared site in `text`: `site_blinded`, in `m.cpp` too. That alone
/// does not reject `m.cpp`. A changed answer in the same reader still does.
#[test]
fn wp584_a_blinded_site_does_not_hide_a_changed_answer() {
    let programs = |swap: &str, equal: &str| {
        let main = format!(
            "#include \"r.h\"\nnamespace legacy {{\n{SHOW}bool eq();\n\
             bool right() {{ Arg a, b; {swap}; return !text()[0] && swaps == 1 && eq(); }}\n}}\n\
             int main() {{ return legacy::right() ? 7 : 50; }}\n"
        );
        let other = format!(
            "#include \"r.h\"\nnamespace legacy {{\n\
             bool eq() {{ Arg a, b; return {equal} && !text()[0]; }}\n}}\n"
        );
        (main, other)
    };
    let breaks = "oth::equal(&a, &b)";
    let changes = "oth::iter_swap(&a, &b)";
    let run = |tag, swap, equal, then| {
        let (main, other) = programs(swap, equal);
        first(tag, &main, &[("b.cpp", &other), ("r.h", LIBRARY)], "", then)
    };
    let changed = "unverified: DerivedChanged: all";
    let of_b = format!("diagnostic: {OPERANDS}: all that b.cpp reads");
    let lost = format!("{of_b}: {REST}");
    let row = format!("b.cpp: diagnostic: {OPERANDS}");
    let own = format!("{changed} of m.cpp: legacy::right(); legacy::show(const legacy::Arg &)");
    let all = format!("{of_b}; {changed} that m.cpp reads: {REST}");
    let stays = ["diagnostic: legacy::eq()", &own, &all];
    let both = run("blind-changed", changes, breaks, ("base_verified", &stays[..]));
    assert_eq!(rejection(both.why()), [&*row, "m.cpp: unverified: DerivedChanged"]);
    let rejected = both.stopped("budget_exhausted");
    assert_eq!(rejected.keys().collect::<Vec<_>>(), [&"b.cpp", &"m.cpp"]);
    assert!(matches!(rejected["b.cpp"][..], [("diagnostic", _)]), "{rejected:?}");
    assert!(rejected["m.cpp"].contains(&("unverified", "DerivedChanged")), "{rejected:?}");
    assert_eq!(both.unverified(), ("mismatch site_blinded", false));

    let then = ("refusal_free", &["diagnostic: legacy::eq()", &*lost][..]);
    let blind = run("blind-only", "swap(a, b)", breaks, then);
    assert_eq!(rejection(blind.why()), [&*row]);
    let rejected = blind.stopped("budget_exhausted");
    assert_eq!(rejected.keys().collect::<Vec<_>>(), [&"b.cpp"]);
    assert!(matches!(rejected["b.cpp"][..], [("diagnostic", _)]), "{rejected:?}");
    assert_eq!(blind.unverified(), ("site_blinded", true));

    let own = format!(
        "{changed} of m.cpp: legacy::eq(); legacy::right(); legacy::show(const legacy::Arg &)"
    );
    let all =
        format!("{}; {changed} that m.cpp reads: {REST}", of_b.replace("legacy::Arg'", "Arg'"));
    let stays = [&*own, &*all];
    let alone = run("changed-only", changes, "a == b", ("base_verified", &stays[..]));
    assert_eq!(rejection(alone.why()), ["m.cpp: unverified: DerivedChanged"]);
    assert_eq!(alone.stopped("budget_exhausted").keys().collect::<Vec<_>>(), [&"m.cpp"]);
    assert_eq!(alone.unverified(), ("mismatch", false));

    let (main, other) = programs("swap(a, b)", "a == b");
    judge("not-blind", &main, &[("b.cpp", &other), ("r.h", LIBRARY)]).published();
}

/// A STATED LIMIT, not wanted behaviour. The target of a namespace alias
/// keeps its old name, which no longer exists after the move. The reader
/// does not build and no step can help it, so what its file declares stays. An
/// alias that nobody uses is enough.
#[test]
fn wp584_limit_an_alias_of_the_moving_namespace_rejects_the_run() {
    let f = "namespace legacy { inline int f() { return 7; } }\n";
    let other =
        "namespace legacy { int other() { return 1; } }\nint use() { return legacy::other(); }\n";
    let main = "int main() { return g(); }\n";
    let programs = [
        ("alias-file", "namespace A = legacy;\nint g() { return A::f(); }\n"),
        ("alias-block", "int g() { namespace A = legacy; return A::f(); }\n"),
        ("alias-unused", "namespace A = legacy;\nint g() { return legacy::f(); }\n"),
        ("alias-none", "int g() { return legacy::f(); }\n"),
    ];
    for (name, use_) in programs {
        let main = format!("{f}{use_}{main}");
        if name == "alias-none" {
            judge(name, &main, &[("b.cpp", other)]).published();
            continue;
        }
        let run = first(
            name,
            &main,
            &[("b.cpp", other)],
            "",
            ("refusal_free", &["diagnostic: expected namespace name: all of m.cpp: legacy::f()"]),
        );
        let row = ("diagnostic", "expected namespace name");
        assert_eq!(
            run.stopped("budget_exhausted"),
            BTreeMap::from([("m.cpp", vec![row])]),
            "{name}"
        );
        assert_eq!(get_u64(run.control(), "judgments"), Some(1));
    }
}

/// `h(A)` stays, by the policy or because the second half of its macro is
/// also made a string. `A` and the generic `h` move, so the call no longer
/// finds `h(A)`. The image builds and returns 50, and nothing is published.
#[test]
fn wp584_a_moved_type_that_loses_its_kept_overload_is_not_published() {
    let start = "#define WRAP(...) __VA_ARGS__ extern const char *const s = #__VA_ARGS__;
namespace legacy { struct A { int x; }; }
namespace legacy { template <class T> int h(T) { return 50; } }
";
    let end = "template <class T> int c(T a) { return h(a); }
int main() { return c(legacy::A{1}); }
";
    let plain = "namespace legacy { int h(A) { return 7; } }\n";
    let string = "#define BOTH namespace legacy { int h(A); } \
                  WRAP(namespace legacy { int h(A) { return 7; } })\nBOTH\n";
    for (name, overload, policy) in [
        ("overload-policy", plain, "stay legacy::h(legacy::A)\n"),
        ("overload-string", string, ""),
        ("overload-moves", plain, ""),
    ] {
        let main = format!("{start}{overload}{end}");
        if name == "overload-moves" {
            judge(name, &main, &[]).published();
            continue;
        }
        let run = first(
            name,
            &main,
            &[],
            policy,
            ("base_verified", &["unverified: DerivedChanged: all of m.cpp: legacy::A; legacy::h"]),
        );
        let row = ("unverified", "DerivedChanged");
        assert_eq!(
            run.stopped("budget_exhausted"),
            BTreeMap::from([("m.cpp", vec![row])]),
            "{name}"
        );
        let image = judged_image(&run.root, &run.summary);
        let mut clang = oracle::oracle().link();
        clang.arg(format!("-std={STANDARD}")).arg("-w").arg(image.join("m.cpp"));
        let out = clang.arg("-o").arg(run.root.join("prog")).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let code = proc::program(run.root.join("prog")).status().unwrap().code();
        assert_eq!(code, Some(50), "{name}");
    }
}

/// STATED LIMITS, not wanted behaviour. Verify has no reading for the
/// qualifier of a pseudo-destructor and rejects a reader of one
/// (`lost-read`, WP-616), also one that no edit reaches (`lost-apart`,
/// WP-623). The qualifier gets no new spelling either (WP-567), so a template
/// that moves with one does not build (`lost-qualified`, WP-616). An
/// unqualified one in a moving template is a changed reading without a site
/// (`lost-plain`, WP-624). All but `lost-qualified` are right images: the one
/// that the engine rejects returns 7 as the sources do.
#[test]
fn wp584_limit_a_right_image_with_a_pseudo_destructor_is_not_published() {
    let library = "#pragma once\nnamespace legacy { struct B { int d = 9; }; }\n\
                   struct Q { int v = 1; };\n\
                   template <class T> int gone(T *p) { return (p->Q::~Q(), 7); }\n";
    let used = "#pragma once\nnamespace legacy { struct B { int d = 9; }; }\n";
    let template = |call: &str| {
        format!(
            "#include \"dep/dep.h\"\n\
             namespace legacy {{ template <class T> int f(T *p) {{ return ({call}, 7); }} }}\n\
             int main() {{ legacy::B s; return legacy::f(&s); }}\n"
        )
    };
    let apart = "namespace legacy { int unrelated() { return 0; } }\n\
                 int main() { return legacy::unrelated() + 7; }\n";
    let other = "#include \"dep/dep.h\"\nint other() { Q q; return gone(&q); }\n";
    let qualified = template("p->B::~B()");
    let plain = template("p->~B()");
    let reads = format!("#include \"dep/dep.h\"\n{apart}");
    let undecided = &[("unverified", "DerivedIndeterminate"), ("unverified", "Indeterminate")][..];
    let changed = &[("finding", "Changed")][..];
    let broken = &[(
        "diagnostic",
        "'B' does not refer to a type name in pseudo-destructor expression; \
         expected the name of type 'T'",
    )][..];
    let programs: [(_, _, _, _, _, _, (_, &[&str])); 4] = [
        (
            "lost-qualified",
            &qualified[..],
            used,
            None,
            "m.cpp",
            broken,
            ("rejected", &["diagnostic: legacy::f"]),
        ),
        (
            "lost-read",
            &reads,
            library,
            None,
            "m.cpp",
            undecided,
            (
                "rejected",
                &["unaccounted spelling/pseudo-destructor-qualifier: all that m.cpp reads: \
                     legacy::unrelated()"],
            ),
        ),
        ("lost-apart", apart, library, Some(other), "b.cpp", undecided, ("rejected", &[])),
        (
            "lost-plain",
            &plain,
            used,
            None,
            "m.cpp",
            changed,
            ("base_verified", &["finding: legacy::f"]),
        ),
    ];
    for (name, main, dep, other, reader, wanted, then) in programs {
        let extra: Vec<_> =
            [("dep/dep.h", dep)].into_iter().chain(other.map(|o| ("b.cpp", o))).collect();
        // Nothing that `b.cpp` reads moves, so nothing can stay for it.
        let (run, stop) = if then.1.is_empty() {
            (judge(name, main, &extra), "rejected")
        } else {
            (first(name, main, &extra, "", then), "budget_exhausted")
        };
        let mut rejected = run.stopped(stop);
        for rows in rejected.values_mut() {
            rows.sort_unstable();
        }
        assert_eq!(rejected, BTreeMap::from([(reader, wanted.to_vec())]), "{name}");
        if wanted == broken {
            continue;
        }
        let image = judged_image(&run.root, &run.summary);
        let mut clang = oracle::oracle().link();
        clang.arg(format!("-std={STANDARD}")).arg("-w");
        clang.arg("-I").arg(run.root.join("src")).arg(image.join("m.cpp"));
        if let Some(other) = other {
            // The image holds the file, but no edit reached it.
            let unit = image.join("b.cpp");
            assert_eq!(fs::read_to_string(&unit).unwrap(), other);
            clang.arg(unit);
        }
        let out = clang.arg("-o").arg(run.root.join("prog")).output().unwrap();
        assert!(out.status.success(), "{name}: {}", String::from_utf8_lossy(&out.stderr));
        let code = proc::program(run.root.join("prog")).status().unwrap().code();
        assert_eq!(code, Some(7), "{name}");
    }
}

/// STATED LIMIT, not wanted behaviour: a use that reaches an enumerator
/// through a using-declaration gets no new spelling, because the owner of
/// the name is not known to be the moving namespace. The search proposes the
/// move all the same, and the use then does not build. `using enum` is the
/// same (Kiln's WP-5578).
#[test]
fn wp584_limit_an_enumerator_by_a_using_declaration_is_not_published() {
    let programs = [
        (
            "enum-declared",
            "namespace legacy { enum class E { a = 7 }; using E::a; }",
            "a",
            "legacy::E; legacy::a",
        ),
        (
            "enum-class",
            "namespace legacy { struct S { enum K { a = 7 }; }; using S::a; }",
            "a",
            "legacy::S; legacy::a",
        ),
        (
            "enum-outside",
            "namespace ext { enum class E { a = 7 }; } namespace legacy { using ext::E::a; }",
            "a",
            "legacy::a",
        ),
        (
            "enum-all",
            "namespace legacy { enum class E { a = 7 }; using enum E; }",
            "a",
            "legacy::E",
        ),
        ("enum-written", "namespace legacy { enum class E { a = 7 }; using E::a; }", "E::a", ""),
        ("enum-unscoped", "namespace legacy { enum E { a = 7 }; using legacy::a; }", "a", ""),
    ];
    for (name, declared, used, held) in programs {
        let main =
            format!("{declared}\nint main() {{ return static_cast<int>(legacy::{used}); }}\n");
        if ["enum-written", "enum-unscoped"].contains(&name) {
            judge(name, &main, &[]).published();
            continue;
        }
        let cause = "diagnostic: use of undeclared identifier 'legacy'";
        let stays = format!("{cause}: all of m.cpp: {held}");
        let run = first(name, &main, &[], "", ("base_verified", &[&stays]));
        let row = ("diagnostic", "use of undeclared identifier 'legacy'");
        assert_eq!(
            run.stopped("budget_exhausted"),
            BTreeMap::from([("m.cpp", vec![row])]),
            "{name}"
        );
    }
}

/// STATED LIMIT, not wanted behaviour. Verify has no reading for a lambda in
/// a `static_assert` at namespace scope, in the underlying type of an
/// enumeration or in an explicit instantiation, and rejects a reader of one.
/// One such line in a file that reads nothing that moves withholds the image
/// of the whole run, although that image is right. WP-643 is to let verify
/// read them, and WP-616 to keep a row that is equal before and after from
/// rejecting a reader. In an initializer the same lambda is read.
#[test]
fn wp584_limit_a_lambda_in_an_untouched_file_withholds_the_run() {
    let main = "namespace legacy { int moves() { return 7; } }\n\
                int main() { return legacy::moves(); }\n";
    let programs = [
        ("lambda-assert", "static_assert([] { return 4; }() == 4);\n", "Indeterminate"),
        ("lambda-enum", "enum E : decltype([] { return 4; }()) { e };\n", "DerivedIndeterminate"),
        (
            "lambda-instantiation",
            "template <int N> int f() { return N; }\ntemplate int f<[] { return 4; }()>();\n",
            "DerivedIndeterminate",
        ),
        ("lambda-variable", "int v = [] { return 4; }();\n", ""),
    ];
    for (name, other, kind) in programs {
        let run = judge(name, main, &[("b.cpp", other)]);
        if kind.is_empty() {
            run.published();
            continue;
        }
        let wanted = BTreeMap::from([("b.cpp", vec![("unverified", kind)])]);
        assert_eq!(run.rejected(), wanted, "{name}");
        let readers = rows(run.why(), "readers");
        let evidence = get_field(&rows(&readers[0], "rows")[0], "evidence").unwrap();
        for side in ["pre", "post"] {
            let what = get_str(get_field(evidence, side).unwrap(), "what");
            assert_eq!(what, Some("unsupported local/closure-owner"), "{name} {side}");
        }
        let image = judged_image(&run.root, &run.summary);
        assert!(!image.join("b.cpp").exists(), "{name}: the image edits b.cpp");
        assert!(fs::read_to_string(image.join("m.cpp")).unwrap().contains("namespace acme"));
        let units = [image.join("m.cpp"), run.root.join("src/b.cpp")];
        let mut clang = oracle::oracle().link();
        clang.arg(format!("-std={STANDARD}")).args(units);
        let out = clang.arg("-o").arg(run.root.join("prog")).output().unwrap();
        assert!(out.status.success(), "{name}: {}", String::from_utf8_lossy(&out.stderr));
        let code = proc::program(run.root.join("prog")).status().unwrap().code();
        assert_eq!(code, Some(7), "{name}");
    }
}

const DEPK: &str = "#pragma once
namespace legacy { struct B { static constexpr int k() { return 7; } };
namespace in { inline int q() { return 6; } } }
#define DEPK() B::k()\n";

/// A using-declaration that a macro writes, or a name that a macro writes
/// inside a lambda, stays behind when what it names moves. The units around
/// it stay then.
#[test]
fn wp584_limit_a_name_that_a_macro_writes_rejects_its_reader() {
    let lambda = "auto make = [] { enum E { a = 7 }; return a; };";
    let function = "auto make() { enum E { a = 7 }; return a; }";
    let rest = "namespace legacy { inline int g() { return static_cast<int>(@a); } }\n\
                int main() { return legacy::g(); }\n\
                namespace legacy { int unrelated() { return 0; } }\n";
    let used = |make: &str| {
        format!(
            "#define UE(x) using FE::x;\n\
             namespace legacy {{ inline {make} using FE = decltype(make()); }}\n\
             namespace legacy {{ UE(a) }}\n{}",
            rest.replace('@', "")
        )
    };
    let nested = |make: &str| {
        format!(
            "#include \"dep/dep.h\"\n#define UE using in::FE::a;\n\
             namespace legacy {{ namespace in {{ inline {make} using FE = decltype(make()); }} }}\n\
             namespace legacy {{ namespace in2 {{ UE }} }}\n{}",
            rest.replace('@', "in2::")
        )
    };
    let all = "stay legacy::FE\nstay legacy::a\nstay legacy::g\n";
    let one = "stay legacy::a\n";
    let wildcard = "stay legacy::in2::*\n";
    let lost = "use of undeclared identifier 'FE'";
    let no_member = "no member named 'FE' in namespace 'legacy::in'";
    let programs: [(_, _, _, _, (_, &[&str])); 6] = [
        ("kept-lambda", used(lambda), all, "split", ("refusal_free", &["split: legacy::make"])),
        (
            "kept-function",
            used(function),
            all,
            "split",
            ("refusal_free", &["split: legacy::make()"]),
        ),
        (
            "using-lambda",
            used(lambda),
            one,
            lost,
            (
                "refusal_free",
                &["diagnostic: legacy::FE; diagnostic: legacy::g(); diagnostic: legacy::make"],
            ),
        ),
        (
            "using-function",
            used(function),
            one,
            lost,
            (
                "refusal_free",
                &["diagnostic: legacy::FE; diagnostic: legacy::g(); diagnostic: legacy::make()"],
            ),
        ),
        (
            "wildcard-lambda",
            nested(lambda),
            wildcard,
            no_member,
            (
                "base_verified",
                &[
                    "diagnostic: legacy::g()",
                    "diagnostic: no member named 'FE' in namespace 'legacy::in': \
                     all of m.cpp: legacy::in::FE; legacy::in::make; legacy::unrelated()",
                ],
            ),
        ),
        (
            "wildcard-function",
            nested(function),
            wildcard,
            no_member,
            (
                "base_verified",
                &[
                    "diagnostic: legacy::g()",
                    "diagnostic: no member named 'FE' in namespace 'legacy::in': \
                     all of m.cpp: legacy::in::FE; legacy::in::make(); legacy::unrelated()",
                ],
            ),
        ),
    ];
    for (name, main, policy, why, then) in programs {
        // Who stays then is the subject of
        // `wp636_the_function_behind_a_staying_type_stays_too` as well.
        rejected_first(name, &main, policy, why, then);
    }
}

/// The first image is rejected for `why`, and the run ends as `then` says.
fn rejected_first(name: &str, main: &str, policy: &str, why: &str, then: (&str, &[&str])) {
    let run = first(name, main, &[("dep/dep.h", DEPK)], policy, then);
    assert!(run.patch.is_empty(), "{name}: {}", run.patch);
    let readers = rows(run.why(), "readers");
    assert_eq!(readers.len(), 1, "{name}: {readers:?}");
    let found = rows(&readers[0], "rows").iter().any(|row| {
        let message = get_field(row, "evidence").and_then(|e| get_str(e, "message"));
        get_str(row, "reason") == Some(why) || message == Some(why)
    });
    assert!(found, "{name}: {readers:?}");
}

/// STATED LIMIT, not wanted behaviour. A macro of a read-only header names a
/// class of the old namespace, in a lambda that is in no unit. The opening
/// around a `static_assert` moves even if every unit stays (WP-693). An explicit
/// instantiation is not edited, but its lambda has no verdict of its own.
#[test]
fn wp584_limit_a_read_only_macro_outside_a_unit_is_not_published() {
    let instantiation = "#include \"dep/dep.h\"\n\
                         namespace legacy { template <int N> int f() { return N; } }\n\
                         namespace legacy { template int f<[] { return DEPK(); }()>(); }\n\
                         int main() { return 7; }\n";
    let assertion = "#include \"dep/dep.h\"\n\
                     namespace legacy { static_assert([] { return DEPK(); }() == 7); }\n\
                     namespace legacy { int unrelated() { return 7; } }\n\
                     int main() { return legacy::unrelated(); }\n";
    let why = "use of undeclared identifier 'B'";
    rejected_first(
        "macro-instantiation",
        instantiation,
        "",
        why,
        ("rejected", &["diagnostic: legacy::f"]),
    );
    let unrelated = "diagnostic: use of undeclared identifier 'B': \
                     all of m.cpp: legacy::unrelated()";
    rejected_first("macro-assertion", assertion, "", why, ("rejected", &[unrelated]));
    let run = judge("macro-instantiation-end", instantiation, &[("dep/dep.h", DEPK)]);
    let undecided = [("unverified", "DerivedIndeterminate")];
    assert_eq!(run.rows(), BTreeMap::from([("m.cpp", undecided.to_vec())]));
    refused_by_gcc(STANDARD, &run.root);
}
