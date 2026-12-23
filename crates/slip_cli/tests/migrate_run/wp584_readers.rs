//! WP-584. Which readers an image is rejected for, and by which rows. The
//! programs have no standard header, so each runs at three standards.
use super::wp438_judge::run_with_standard;
use super::wp463_ladders::{report, rows};
use super::wp584_operators::judged_image;
use super::*;
use std::collections::BTreeMap;

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];

struct Judged {
    root: case_scratch::Scratch,
    summary: Value,
    patch: String,
}

/// Runs the judged control. Sources and published image are built with
/// Clang, and both programs have to return 7.
fn judge(tag: &str, standard: &str, main: &str, extra: &[(&str, &str)]) -> Judged {
    judge_with_policy(tag, standard, main, extra, "")
}

fn judge_with_policy(
    tag: &str,
    standard: &str,
    main: &str,
    extra: &[(&str, &str)],
    policy: &str,
) -> Judged {
    let root = test_root(&format!("wp584-{tag}-{standard}"));
    let options = &["--judged-control"];
    let summary = run_with_standard(&root, "40", main, policy, extra, options, standard);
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
        clang.arg(format!("-std={standard}")).args(&units);
        if image {
            clang.arg("-ivfsoverlay").arg(root.join("vfs.json"));
        }
        let out = clang.arg("-o").arg(root.join("prog")).output().unwrap();
        assert!(out.status.success(), "{tag}: {}", String::from_utf8_lossy(&out.stderr));
        let code = proc::program(root.join("prog")).status().unwrap().code();
        assert_eq!(code, Some(7), "{tag} {standard} image {image}: {patch}");
    }
    Judged { root, summary, patch }
}

fn file_name(reader: &Value) -> &str {
    Path::new(get_str(reader, "main").unwrap()).file_name().unwrap().to_str().unwrap()
}

impl Judged {
    fn control(&self) -> &Value {
        report(&self.summary).get("judged_control").unwrap()
    }

    fn published(&self) {
        assert_eq!(get_str(&self.summary, "stop_reason"), Some("refusal_free"));
        assert!(!self.patch.is_empty());
        assert!(rows(self.control(), "unverified").iter().all(accepted), "{:?}", self.control());
    }

    /// The rows of each rejected reader: the reason, and the kind or the
    /// message of its evidence.
    fn rejected(&self) -> BTreeMap<&str, Vec<(&str, &str)>> {
        assert_eq!(get_str(&self.summary, "stop_reason"), Some("rejected"));
        assert!(self.patch.is_empty(), "{}", self.patch);
        let row = |r| {
            let evidence = get_field(r, "evidence").unwrap();
            let text = get_str(evidence, "kind").or_else(|| get_str(evidence, "message"));
            (get_str(r, "reason").unwrap(), text.unwrap())
        };
        let readers = rows(self.control().get("unpublished").unwrap(), "readers");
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
    for standard in STANDARDS {
        let split = judge("swap-split", standard, &main, &[("r.h", LIBRARY)]);
        let wanted = BTreeMap::from([("m.cpp", vec![("unverified", "DerivedChanged")])]);
        assert_eq!(split.rejected(), wanted, "{standard}");
        let c = split.control();
        assert_eq!(rows(c, "stopped_by_verify_alone").len(), 1, "{c:?}");
        judge("swap-together", standard, &moves, &[("r.h", &library)]).published();
    }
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
    for standard in STANDARDS {
        let run = |tag, swap, equal| {
            let (main, other) = programs(swap, equal);
            judge(tag, standard, &main, &[("b.cpp", &other), ("r.h", LIBRARY)])
        };
        let both = run("blind-changed", changes, breaks);
        let rejected = both.rejected();
        assert_eq!(rejected.keys().collect::<Vec<_>>(), [&"b.cpp", &"m.cpp"], "{standard}");
        assert!(matches!(rejected["b.cpp"][..], [("diagnostic", _)]), "{rejected:?}");
        assert!(rejected["m.cpp"].contains(&("unverified", "DerivedChanged")), "{rejected:?}");
        assert_eq!(both.unverified(), ("mismatch site_blinded", false), "{standard}");

        let blind = run("blind-only", "swap(a, b)", breaks);
        let rejected = blind.rejected();
        assert_eq!(rejected.keys().collect::<Vec<_>>(), [&"b.cpp"], "{standard}");
        assert!(matches!(rejected["b.cpp"][..], [("diagnostic", _)]), "{rejected:?}");
        assert_eq!(blind.unverified(), ("site_blinded", true), "{standard}");

        let alone = run("changed-only", changes, "a == b");
        assert_eq!(alone.rejected().keys().collect::<Vec<_>>(), [&"m.cpp"], "{standard}");
        assert_eq!(alone.unverified(), ("mismatch", false), "{standard}");

        run("not-blind", "swap(a, b)", "a == b").published();
    }
}

/// A STATED LIMIT, not wanted behaviour. The target of a namespace alias
/// keeps its old name, which no longer exists after the move. The reader
/// does not build and no step can help it, so nothing is published. An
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
    for standard in STANDARDS {
        for (name, use_) in programs {
            let run = judge(name, standard, &format!("{f}{use_}{main}"), &[("b.cpp", other)]);
            if name == "alias-none" {
                run.published();
                continue;
            }
            let row = ("diagnostic", "expected namespace name");
            assert_eq!(run.rejected(), BTreeMap::from([("m.cpp", vec![row])]), "{name} {standard}");
            assert_eq!(get_u64(run.control(), "judgments"), Some(1));
        }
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
    for standard in STANDARDS {
        for (name, overload, policy) in [
            ("overload-policy", plain, "stay legacy::h(legacy::A)\n"),
            ("overload-string", string, ""),
            ("overload-moves", plain, ""),
        ] {
            let main = format!("{start}{overload}{end}");
            let run = judge_with_policy(name, standard, &main, &[], policy);
            if name == "overload-moves" {
                run.published();
                continue;
            }
            let row = ("unverified", "DerivedChanged");
            assert_eq!(run.rejected(), BTreeMap::from([("m.cpp", vec![row])]), "{name} {standard}");
            let image = judged_image(&run.root, &run.summary);
            let mut clang = oracle::oracle().link();
            clang.arg(format!("-std={standard}")).arg("-w").arg(image.join("m.cpp"));
            let out = clang.arg("-o").arg(run.root.join("prog")).output().unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            let code = proc::program(run.root.join("prog")).status().unwrap().code();
            assert_eq!(code, Some(50), "{name} {standard}");
        }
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
    let programs = [
        ("lost-qualified", &qualified[..], used, None, "m.cpp", broken),
        ("lost-read", &reads, library, None, "m.cpp", undecided),
        ("lost-apart", apart, library, Some(other), "b.cpp", undecided),
        ("lost-plain", &plain, used, None, "m.cpp", changed),
    ];
    for standard in STANDARDS {
        for (name, main, dep, other, reader, wanted) in programs {
            let extra: Vec<_> =
                [("dep/dep.h", dep)].into_iter().chain(other.map(|o| ("b.cpp", o))).collect();
            let run = judge(name, standard, main, &extra);
            let mut rejected = run.rejected();
            for rows in rejected.values_mut() {
                rows.sort_unstable();
            }
            assert_eq!(rejected, BTreeMap::from([(reader, wanted.to_vec())]), "{name} {standard}");
            if wanted == broken {
                continue;
            }
            let image = judged_image(&run.root, &run.summary);
            let mut clang = oracle::oracle().link();
            clang.arg(format!("-std={standard}")).arg("-w");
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
            assert_eq!(code, Some(7), "{name} {standard}");
        }
    }
}

/// STATED LIMIT, not wanted behaviour: a use that reaches an enumerator
/// through a using-declaration gets no new spelling, because the owner of
/// the name is not known to be the moving namespace. The search proposes the
/// move all the same, and the use then does not build. Kiln's WP-5578, and
/// WP-580 for `using enum`.
#[test]
fn wp584_limit_an_enumerator_by_a_using_declaration_is_not_published() {
    let programs = [
        ("enum-declared", "namespace legacy { enum class E { a = 7 }; using E::a; }", "a"),
        ("enum-class", "namespace legacy { struct S { enum K { a = 7 }; }; using S::a; }", "a"),
        (
            "enum-outside",
            "namespace ext { enum class E { a = 7 }; } namespace legacy { using ext::E::a; }",
            "a",
        ),
        ("enum-all", "namespace legacy { enum class E { a = 7 }; using enum E; }", "a"),
        ("enum-written", "namespace legacy { enum class E { a = 7 }; using E::a; }", "E::a"),
        ("enum-unscoped", "namespace legacy { enum E { a = 7 }; using legacy::a; }", "a"),
    ];
    for standard in ["c++20", "c++23"] {
        for (name, declared, used) in programs {
            let main =
                format!("{declared}\nint main() {{ return static_cast<int>(legacy::{used}); }}\n");
            let run = judge(name, standard, &main, &[]);
            if ["enum-written", "enum-unscoped"].contains(&name) {
                run.published();
                continue;
            }
            let row = ("diagnostic", "use of undeclared identifier 'legacy'");
            assert_eq!(run.rejected(), BTreeMap::from([("m.cpp", vec![row])]), "{name} {standard}");
        }
    }
}
