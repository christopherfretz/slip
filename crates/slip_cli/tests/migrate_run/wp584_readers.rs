//! WP-584. Which readers an image is rejected for, and by which rows. The
//! programs have no standard header. They give the same result as C++17, C++20
//! and C++23, and run as C++23.
use super::built::{gcc, with_linker};
use super::one_pass::by_digest;
use super::wp438_judge::run_with_standard;
use super::wp463_ladders::{report, rows};
use super::wp571_split::listed_first;
use super::wp584_compilers::{code_at, published};
use super::wp584_operators::judged_image;
use super::wp636_stays::{Then, causes, first_answer, refused_by_gcc, rejection, stays};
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
    judge_within("40", tag, main, extra, policy, &[])
}

fn judge_within(
    judge_rounds: &str,
    tag: &str,
    main: &str,
    extra: &[(&str, &str)],
    policy: &str,
    options: &[&str],
) -> Judged {
    let root = test_root(&format!("wp584-{tag}"));
    let options = [&["--judged-control"], options].concat();
    let summary = run_with_standard(&root, judge_rounds, main, policy, extra, &options, STANDARD);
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
/// The one stay for the `swap` that the library would replace.
const SWAP: &str = "emitted: legacy::swap(legacy::Arg &, legacy::Arg &)";
/// The row and the stay of a file whose comparison of two `Arg` is lost.
const OPERANDS: &str = "invalid operands to binary expression ('legacy::Arg' and 'legacy::Arg')";

/// The first answer of a run that is rejected. It then ends as `then` says.
fn first(
    tag: &str,
    main: &str,
    extra: &[(&str, &str)],
    policy: &str,
    then: (&str, &[&str]),
) -> Judged {
    first_with(tag, main, extra, policy, &[], then)
}

/// The same with `options`: `--records-only` where the comparison would decide the row.
fn first_with(
    tag: &str,
    main: &str,
    extra: &[(&str, &str)],
    policy: &str,
    options: &[&str],
    (stop, stays): (&str, &[&str]),
) -> Judged {
    first_answer(
        STANDARD,
        &Then { stop, stays, value: 7 },
        |run: &Judged| (&run.root, &run.summary),
        |rounds, mark| {
            let (rounds, tag) = (rounds.to_string(), format!("{tag}-{mark}"));
            judge_within(&rounds, &tag, main, extra, policy, options)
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
    /// message of its evidence. The run ends with `stop`, and no unit stayed.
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
/// The one row is verify's `DerivedChanged`, which rejects a reader (WP-609).
/// No other rule sees it.
#[test]
fn wp584_a_swap_that_the_library_replaces_is_one_changed_row() {
    let _back_out = back_out::back_out();
    let main = format!(
        "#include \"r.h\"\nnamespace legacy {{\n{SHOW}\
         bool right() {{ Arg a, b; oth::iter_swap(&a, &b); return swaps == 1; }}\n}}\n\
         int main() {{ return legacy::right() ? 7 : 50; }}\n"
    );
    let moves = main.replace(SHOW, "");
    let library = LIBRARY.replace(PRINT, "");
    // The comparison names the `swap`, which stays with its class (WP-799).
    let stays = [SWAP];
    let then = ("refusal_free", &stays[..]);
    let split = first("swap-split", &main, &[("r.h", LIBRARY)], "", then);
    assert_eq!(rejection(split.why()), ["m.cpp: finding: DerivedChanged"]);
    let wanted = BTreeMap::from([("m.cpp", vec![("finding", "DerivedChanged")])]);
    assert_eq!(split.stopped("budget_exhausted"), wanted);
    let c = split.control();
    assert!(rows(c, "stopped_by_verify_alone").is_empty(), "{c:?}");
    judge("swap-together", &moves, &[("r.h", &library)]).published();
}

/// `b.cpp` does not build after the move, so nobody answers for its reading
/// of the shared site in `text`: `site_blinded`, in `m.cpp` too. That alone
/// does not reject `m.cpp`. A changed answer in the same reader still does.
#[test]
fn wp584_a_blinded_site_does_not_hide_a_changed_answer() {
    let _back_out = back_out::back_out();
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
    let swap = "oth::iter_swap(&a, &b)";
    let run = |tag, swap, equal, then| {
        let (main, other) = programs(swap, equal);
        first(tag, &main, &[("b.cpp", &other), ("r.h", LIBRARY)], "", then)
    };
    let of_b = format!("diagnostic: {OPERANDS}: all that b.cpp reads");
    let lost = format!("{of_b}: {REST}");
    let row = format!("b.cpp: diagnostic: {OPERANDS}");
    let rest = REST.replace("legacy::swap(legacy::Arg &, legacy::Arg &); ", "");
    let left = format!("{of_b}: {rest}");
    let stays = [SWAP, "diagnostic: legacy::eq()", &left];
    let both = run("blind-changed", swap, breaks, ("refusal_free", &stays[..]));
    assert_eq!(rejection(both.why()), [&*row, "m.cpp: finding: DerivedChanged"]);
    let rejected = both.stopped("budget_exhausted");
    assert_eq!(rejected.keys().collect::<Vec<_>>(), [&"b.cpp", &"m.cpp"]);
    assert!(matches!(rejected["b.cpp"][..], [("diagnostic", _)]), "{rejected:?}");
    assert!(rejected["m.cpp"].contains(&("finding", "DerivedChanged")), "{rejected:?}");
    assert_eq!(both.unverified(), ("mismatch site_blinded", false));

    let then = ("refusal_free", &["diagnostic: legacy::eq()", &*lost][..]);
    let blind = run("blind-only", "swap(a, b)", breaks, then);
    assert_eq!(rejection(blind.why()), [&*row]);
    let rejected = blind.stopped("budget_exhausted");
    assert_eq!(rejected.keys().collect::<Vec<_>>(), [&"b.cpp"]);
    assert!(matches!(rejected["b.cpp"][..], [("diagnostic", _)]), "{rejected:?}");
    assert_eq!(blind.unverified(), ("site_blinded", true));

    let alone = run("changed-only", swap, "a == b", ("refusal_free", &[SWAP][..]));
    assert_eq!(rejection(alone.why()), ["m.cpp: finding: DerivedChanged"]);
    assert_eq!(alone.stopped("budget_exhausted").keys().collect::<Vec<_>>(), [&"m.cpp"]);
    assert_eq!(alone.unverified(), ("mismatch", false));

    let (main, other) = programs("swap(a, b)", "a == b");
    judge("not-blind", &main, &[("b.cpp", &other), ("r.h", LIBRARY)]).published();
}

/// The target of a namespace alias names the moved namespace, also where
/// nobody uses the alias (`alias_targets.rs` has the rule).
#[test]
fn wp584_an_alias_of_the_moving_namespace_moves_with_it() {
    let _judge = by_digest();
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
        let run = judge(name, &format!("{f}{use_}{main}"), &[("b.cpp", other)]);
        run.published();
        assert_eq!(run.patch.contains("namespace A = ::acme;"), name != "alias-none", "{name}");
        assert_eq!(get_u64(run.control(), "judgments"), Some(1));
    }
}

/// `h(A)` stays, by the policy or because the second half of its macro is
/// also made a string. `A` and the generic `h` move, so the call no longer
/// finds `h(A)`. The image builds and returns 50, and nothing is published.
#[test]
fn wp584_a_moved_type_that_loses_its_kept_overload_is_not_published() {
    let _back_out = back_out::back_out();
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
            (
                "base_verified",
                &[
                    // The compiled code names `h` (WP-863), and `A` alone does not build.
                    "emitted: legacy::h",
                    "diagnostic: use of undeclared identifier 'h': all of m.cpp: legacy::A",
                ],
            ),
        );
        let row = ("finding", "DerivedChanged");
        // The value of `s` holds the changed text too (Kiln WP-5584).
        let rows = vec![row; if name == "overload-string" { 2 } else { 1 }];
        assert_eq!(run.stopped("budget_exhausted"), BTreeMap::from([("m.cpp", rows)]), "{name}");
        let image = judged_image(&run.root, &run.summary);
        let mut clang = oracle::oracle().link();
        clang.arg(format!("-std={STANDARD}")).arg("-w").arg(image.join("m.cpp"));
        let out = clang.arg("-o").arg(run.root.join("prog")).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let code = proc::program(run.root.join("prog")).status().unwrap().code();
        assert_eq!(code, Some(50), "{name}");
    }
}

/// A read-only header with a destructor call, and a file that reads it.
const DESTROYS: &str = "struct Q { int v = 1; };
template <class T> int gone(T *p) { return (p->Q::~Q(), 7); }
";
/// The same with the qualified destructor name of a scalar, which the front end does not keep.
pub(super) const DESTROYS_INT: &str = "struct Q { int v = 1; };
typedef int I;
template <class T> int gone(T *) { int i = 0; return (i.I::~I(), 7); }
";
pub(super) const APART: &str = "namespace legacy { int unrelated() { return 0; } }
int main() { return legacy::unrelated() + 7; }
";

/// STATED LIMITS, not wanted behaviour. The front end does not keep the
/// qualifier of the pseudo-destructor of a scalar, so verify rejects an edited
/// reader of one (`lost-read`; WP-623 has the reader that no edit reaches). The
/// runs that are rejected have `--records-only`: otherwise the comparison decides such a
/// reader (`closed_world_limits.rs`). It keeps the one of `p->Q::~Q()` since
/// WP-923, and `read` is published. The
/// qualifier gets no new spelling either (WP-567), so a template
/// that moves with one does not build (`lost-qualified`, WP-616). An
/// unqualified one in a moving template is a changed reading without a site
/// (`lost-plain`, WP-624). All but `lost-qualified` are right images: the one
/// that the engine rejects returns 7 as the sources do.
#[test]
fn wp584_limit_a_right_image_with_a_pseudo_destructor_is_not_published() {
    let _back_out = back_out::back_out();
    let used = "#pragma once\nnamespace legacy { struct B { int d = 9; }; }\n";
    let library = &format!("{used}{DESTROYS_INT}");
    let template = |call: &str| {
        format!(
            "#include \"dep/dep.h\"\n\
             namespace legacy {{ template <class T> int f(T *p) {{ return ({call}, 7); }} }}\n\
             int main() {{ legacy::B s; return legacy::f(&s); }}\n"
        )
    };
    let qualified = template("p->B::~B()");
    let plain = template("p->~B()");
    let reads = format!("#include \"dep/dep.h\"\n{APART}");
    let read = "unaccounted spelling/pseudo-destructor-qualifier: all that m.cpp reads: \
                legacy::unrelated()";
    let undecided = &[("unverified", "DerivedIndeterminate"), ("unverified", "Indeterminate")][..];
    let changed =
        &[("finding", "Changed"), ("finding", "DerivedChanged"), ("finding", "DerivedChanged")][..];
    let broken = &[(
        "diagnostic",
        "'B' does not refer to a type name in pseudo-destructor expression; \
         expected the name of type 'T'",
    )][..];
    let programs: [(_, _, _, _, (_, &[&str])); 3] = [
        (
            "lost-qualified",
            &qualified[..],
            used,
            broken,
            ("base_verified", &["diagnostic: legacy::f"]),
        ),
        ("lost-read", &reads, library, undecided, ("base_verified", &[read])),
        ("lost-plain", &plain, used, changed, ("base_verified", &["finding: legacy::f"])),
    ];
    for (name, main, dep, wanted, then) in programs {
        let records: &[&str] = if name == "lost-read" { &["--records-only"] } else { &[] };
        let run = first_with(name, main, &[("dep/dep.h", dep)], "", records, then);
        let mut rejected = run.stopped("budget_exhausted");
        for rows in rejected.values_mut() {
            rows.sort_unstable();
        }
        assert_eq!(rejected, BTreeMap::from([("m.cpp", wanted.to_vec())]), "{name}");
        if wanted == broken {
            continue;
        }
        let image = judged_image(&run.root, &run.summary);
        let mut clang = oracle::oracle().link();
        clang.arg(format!("-std={STANDARD}")).arg("-w");
        clang.arg("-I").arg(run.root.join("src")).arg(image.join("m.cpp"));
        let out = clang.arg("-o").arg(run.root.join("prog")).output().unwrap();
        assert!(out.status.success(), "{name}: {}", String::from_utf8_lossy(&out.stderr));
        let code = proc::program(run.root.join("prog")).status().unwrap().code();
        assert_eq!(code, Some(7), "{name}");
    }

    let run = judge("read", &reads, &[("dep/dep.h", &format!("{used}{DESTROYS}"))]);
    run.published();
    assert!(run.patch.contains("+namespace acme { int unrelated()"), "{}", run.patch);
}

/// A use that reaches an enumerator through a using-declaration or a `using
/// enum` moves with it. Until Kiln's WP-5578 (pin of WP-630) the owner of such
/// a name was not known to be the moving namespace. The use kept `legacy::a`,
/// did not build after the move, and the image was rejected. The programs return 7
/// before and after with GCC too.
#[test]
fn wp584_an_enumerator_by_a_using_declaration_is_published() {
    let _judge = by_digest();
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
    let gcc = gcc("an enumerator by a using-declaration");
    for (name, declared, used) in programs {
        let main =
            format!("{declared}\nint main() {{ return static_cast<int>(legacy::{used}); }}\n");
        let run = judge(name, &main, &[]);
        run.published();
        if let Some(gcc) = &gcc {
            for file in [run.root.join("src/m.cpp"), published(&run.root)] {
                let code = code_at(STANDARD, &run.root, with_linker(gcc), &file);
                assert_eq!(code, Some(7), "{name}: {}", file.display());
            }
        }
        let moved = format!("+int main() {{ return static_cast<int>(acme::{used}); }}");
        assert!(run.patch.contains(&moved), "{name}: {}", run.patch);
    }
}

/// `m.cpp`, and what the other file does with it.
pub(super) const MOVES: &str = "namespace legacy { int moves() { return 7; } }
int other();
int main() { return legacy::moves() + other(); }
";
pub(super) const USES: &str = "namespace legacy { int moves(); }
int other() { return legacy::moves() - 7; }
";
pub(super) const LAMBDA_ASSERT: &str = "static_assert([] { return 4; }() == 4);\n";
pub(super) const LAMBDA_ENUM: &str = "enum E : decltype([] { return 4; }()) { e };\n";
pub(super) const LAMBDA_INSTANTIATION: &str = "template <int N> int f() { return N; }
template int f<[] { return 4; }()>();
";

/// STATED LIMIT, not wanted behaviour. Verify has no reading for a lambda in
/// a `static_assert` at namespace scope, in the underlying type of an
/// enumeration or in an explicit instantiation, and rejects an edited reader
/// of one. One such line in a file that names what moves refuses the image,
/// although that image is right. All that the file reads stays then (WP-636),
/// which here is all that could move. The rejected runs have
/// `--records-only`: otherwise the comparison decides the row (`closed_world_limits.rs`).
/// WP-643 is to let verify read them. In an initializer the same lambda is read. WP-623 has
/// the same lines in a file that no edit reaches.
#[test]
fn wp584_limit_a_lambda_in_an_edited_file_withholds_the_run() {
    let _back_out = back_out::back_out();
    let programs = [
        ("lambda-assert", LAMBDA_ASSERT, "Indeterminate"),
        ("lambda-enum", LAMBDA_ENUM, "DerivedIndeterminate"),
        ("lambda-instantiation", LAMBDA_INSTANTIATION, "DerivedIndeterminate"),
        ("lambda-variable", "int v = [] { return 4; }();\n", ""),
    ];
    for (name, other, kind) in programs {
        let b = format!("{other}{USES}");
        let extra = [("b.cpp", &*b)];
        if kind.is_empty() {
            judge(name, MOVES, &extra).published();
            continue;
        }
        let stays = ["unsupported local/closure-owner: all that b.cpp reads: legacy::moves()"];
        let then = ("base_verified", &stays[..]);
        let run = first_with(name, MOVES, &extra, "", &["--records-only"], then);
        let wanted = BTreeMap::from([("b.cpp", vec![("unverified", kind)])]);
        assert_eq!(run.stopped("budget_exhausted"), wanted, "{name}");
        let readers = rows(run.why(), "readers");
        let evidence = get_field(&rows(&readers[0], "rows")[0], "evidence").unwrap();
        for side in ["pre", "post"] {
            let what = get_str(get_field(evidence, side).unwrap(), "what");
            assert_eq!(what, Some("unsupported local/closure-owner"), "{name} {side}");
        }
        let image = judged_image(&run.root, &run.summary);
        let units = [image.join("m.cpp"), image.join("b.cpp")];
        for unit in &units {
            assert!(fs::read_to_string(unit).unwrap().contains("namespace acme"), "{name}");
        }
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
/// inside a lambda, stays behind when what it names moves. What it names stays
/// too, before the first judgment (WP-726), and only the unrelated unit moves. The run
/// publishes that once the stays are declared (WP-980).
#[test]
fn wp584_limit_a_name_that_a_macro_writes_keeps_what_it_names() {
    let _judge = by_digest();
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
    // The user of the enumerator moves and names it where it stays (WP-630). GCC
    // returns 7 as well, before and after. At C++17 it refuses the sources: a
    // using-declaration cannot name an enumeration's scope there.
    let programs: [(_, _, _, &[&str]); 6] = [
        ("kept-lambda", used(lambda), all, &["legacy::make"]),
        ("kept-function", used(function), all, &["legacy::make()"]),
        ("using-lambda", used(lambda), one, &["legacy::FE", "legacy::make"]),
        ("using-function", used(function), one, &["legacy::FE", "legacy::make()"]),
        ("wildcard-lambda", nested(lambda), wildcard, &["legacy::in::FE", "legacy::in::make"]),
        (
            "wildcard-function",
            nested(function),
            wildcard,
            &["legacy::in::FE", "legacy::in::make()"],
        ),
    ];
    for (name, main, policy, stays) in programs {
        let (extra, judged) = ([("dep/dep.h", DEPK)], ["--judged-control"]);
        let tag = format!("wp584-{name}");
        let (_, declared) = listed_first(STANDARD, &tag, &main, &extra, policy, &judged, stays);
        let run = judge_with_policy(name, &main, &extra, &declared);
        assert_eq!(get_str(&run.summary, "stop_reason"), Some("refusal_free"), "{name}");
        assert_eq!(causes(&run.root, &run.summary), [""; 0], "{name}");
        assert_eq!(get_u64(run.control(), "judgments"), Some(1), "{name}");
        let g =
            |a| format!("+namespace acme {{ inline int g() {{ return static_cast<int>({a}); }} }}");
        let mut lines = match policy {
            _ if policy == one => vec![g("::legacy::a")],
            _ if policy == wildcard => vec![g("::legacy::in2::a")],
            _ => vec![],
        };
        lines.push("+namespace acme { int unrelated() { return 0; } }".into());
        let changed = run.patch.lines().filter(|l| l.starts_with("+namespace"));
        assert_eq!(changed.collect::<Vec<_>>(), lines, "{name}");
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
    let _back_out = back_out::back_out();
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
        ("base_verified", &["diagnostic: legacy::f"]),
    );
    let unrelated = "diagnostic: use of undeclared identifier 'B': \
                     all of m.cpp: legacy::unrelated()";
    rejected_first("macro-assertion", assertion, "", why, ("rejected", &[unrelated]));
    let run = judge("macro-instantiation-end", instantiation, &[("dep/dep.h", DEPK)]);
    // `f` stays, so no edit reaches `m.cpp`, whose lambda has no digest (WP-623).
    let [reader] = rows(run.control(), "overruled") else { panic!("{:?}", run.control()) };
    let kinds = rows(reader, "rows").iter().map(|row| get_str(row, "kind").unwrap());
    assert_eq!((file_name(reader), kinds.collect()), ("m.cpp", vec!["DerivedIndeterminate"]));
    refused_by_gcc(STANDARD, &run.root);
}
