//! WP-622. A function or variable with C language linkage is one entity,
//! whichever namespaces declare it ([dcl.link]/7), and GCC gives each
//! namespace a declaration of its own. A migration leaves its declarations in
//! the namespaces they share (`spec/landed/migrate/WP-622.md`). A program
//! returns the same before and after, with Clang and with GCC.
use super::wp463_ladders::rows;
use super::wp571_split::{LADDERS, Run, migrate_flags};
use super::*;

pub(super) const STANDARDS: [&str; 2] = ["-std=c++20", "-std=c++23"];
pub(super) const MODES: [(&str, &[&str]); 3] =
    [("judged", &["--judged-control"]), ("ladders", LADDERS), ("ordinary", &[])];
const PICK: &str = "template <class T, int V = legacy::look(T{3})> int pick(int) { return 1; }\n\
                    template <class T> int pick(...) { return 2; }\n";

/// GCC 13 and GCC 14, each with its version, where found.
fn gcc_tools() -> &'static [(oracle::Subject, String)] {
    static TOOLS: std::sync::OnceLock<Vec<(oracle::Subject, String)>> = std::sync::OnceLock::new();
    let version = |gcc: &oracle::Subject| {
        let out = gcc.command().arg("-dumpfullversion").output().unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    };
    TOOLS.get_or_init(|| {
        let found = |major: &str| {
            [format!("g++-{major}"), "g++".to_owned()].iter().find_map(|name| {
                let gcc = oracle::find_subject(&[name])?;
                let version = version(&gcc);
                version.starts_with(&format!("{major}.")).then_some((gcc, version))
            })
        };
        ["13", "14"].iter().filter_map(|major| found(major)).collect()
    })
}

/// GCC 13, else GCC 14.
pub(super) fn gcc_tool() -> Option<&'static (oracle::Subject, String)> {
    gcc_tools().first()
}

/// What GCC's programs of `sources` and of `run`'s image return at `-O2`.
/// GCC is not optional where every tool is required.
pub(super) fn gcc(run: &Run, tag: &str, standard: &str, units: &[&str]) -> Option<[i32; 2]> {
    let built = |value: Option<i32>| value.unwrap_or_else(|| panic!("{tag}: {}", run.patch));
    gcc_or_none(run, tag, standard, units).map(|values| values.map(built))
}

/// The same, with `None` for a program that GCC does not build.
pub(super) fn gcc_or_none(
    run: &Run,
    tag: &str,
    standard: &str,
    units: &[&str],
) -> Option<[Option<i32>; 2]> {
    gccs(run, tag, standard, units, 1).pop()
}

/// The same of the first `most` compilers of [`gcc_tools`].
pub(super) fn gccs(
    run: &Run,
    tag: &str,
    standard: &str,
    units: &[&str],
    most: usize,
) -> Vec<[Option<i32>; 2]> {
    let tools = || gcc_tools().iter().take(most);
    if tools().next().is_none() {
        let required = std::env::var_os("SLIP_REQUIRE_ALL").is_some_and(|v| v == "1");
        assert!(!required, "{tag}: neither GCC 13 nor GCC 14 on PATH (SLIP_REQUIRE_ALL=1)");
        eprintln!("SKIP {tag}, GCC half: neither GCC 13 nor GCC 14 on PATH");
        return Vec::new();
    }
    let src = run.root.join("src");
    let returned = |(gcc, version): &(oracle::Subject, String), image: &str| {
        eprintln!("{tag} {image}: GCC {version}, -O2");
        let program = run.root.join("gcc-prog");
        let mut build = gcc.command();
        // The driver looks for the linker on PATH.
        build.env("PATH", std::env::var_os("PATH").unwrap()).env("TMPDIR", &*run.root);
        build.args([standard, "-w", "-O2", "-I.", "-o"]).arg(&program).args(units);
        let out = build.current_dir(&src).output().unwrap();
        if !out.status.success() {
            eprintln!("{tag} {image}: {}", String::from_utf8_lossy(&out.stderr));
            return None;
        }
        Some(proc::program(program).status().unwrap().code().unwrap())
    };
    let before: Vec<_> = tools().map(|gcc| returned(gcc, "sources")).collect();
    if run.patch.is_empty() {
        return before.into_iter().map(|value| [value; 2]).collect();
    }
    let mut patch = proc::tool("patch");
    patch.args(["-s", "-p0", "-d"]).arg(&src).arg("-i").arg(run.root.join("final.patch"));
    assert!(patch.status().unwrap().success(), "{tag}: {}", run.patch);
    before.into_iter().zip(tools()).map(|(value, gcc)| [value, returned(gcc, "image")]).collect()
}

/// The programs in which GCC tells the two names of a split entity apart:
/// what a header declares, and the file with the definition. Each returns 1.
const FORMS: [(&str, &str, &str); 11] = [
    (
        "constant",
        "namespace legacy { extern \"C\" constexpr int hv(int);\n\
         template <class T> constexpr int look(T t) { return hv(t); } }\n",
        "namespace legacy { extern \"C\" constexpr int hv(int a) { return a; } }\n\
         PICK int go() { return pick<int>(0); }\n",
    ),
    (
        "address",
        "namespace legacy { extern \"C\" int hv(int);\n\
         inline bool same(int (*f)(int)) { return f == &hv; } }\n",
        "namespace legacy { extern \"C\" int hv(int a) { return a; } }\n\
         int go() { return legacy::same(&legacy::hv) ? 1 : 2; }\n",
    ),
    (
        "argument",
        "namespace legacy { extern \"C\" int hv(int);\n\
         template <int (*)(int)> struct T { static constexpr int v = 2; };\n\
         template <> struct T<&hv> { static constexpr int v = 1; }; }\n",
        "namespace legacy { extern \"C\" int hv(int a) { return a; } }\n\
         namespace legacy { int f() { return T<&hv>::v; } }\nint go() { return legacy::f(); }\n",
    ),
    (
        "friend",
        "namespace legacy { extern \"C\" int hv(int);\n\
         class K { int n = 1; friend int hv(int); }; }\n",
        "namespace legacy { extern \"C\" int hv(int a) { return K().n + a; } }\n\
         int go() { return legacy::hv(0); }\n",
    ),
    (
        "constructor",
        "namespace legacy { extern \"C\" __attribute__((constructor)) void hv(); }\n",
        "int n = 2;\nnamespace legacy { extern \"C\" void hv() { n = 1; } }\n\
         int go() { return n; }\n",
    ),
    (
        "variable-constant",
        "namespace legacy { extern \"C\" const int hv;\n\
         template <class T> constexpr int look(T) { return hv; } }\n",
        "namespace legacy { extern \"C\" const int hv = 3; }\n\
         PICK int go() { return pick<int>(0); }\n",
    ),
    (
        "variable-store",
        "namespace legacy { extern \"C\" int hv; }\ninline int get() { return legacy::hv; }\n",
        "namespace legacy { extern \"C\" { int hv = 0; } }\n\
         namespace legacy { inline void set(int x) { hv = x; } }\n\
         int go() { legacy::set(3); int a = get(); legacy::set(2); return a - get(); }\n",
    ),
    (
        "variable-bound",
        "namespace legacy { extern \"C\" const int hv;\n\
         template <class T> constexpr int look(T) { return hv; } }\n",
        "namespace legacy { extern \"C\" const int hv = 3; }\nint a[legacy::look(0)];\n\
         int go() { return sizeof(a) / sizeof(int) - 2; }\n",
    ),
    (
        "block-function",
        "namespace legacy { extern \"C\" { inline auto p() { int hv(int); return &hv; } } }\n",
        "namespace legacy { extern \"C\" int hv(int a) { return a; } }\n\
         namespace legacy { inline bool same(int (*f)(int)) { return f == &hv; } }\n\
         int go() { return legacy::same(legacy::p()) ? 1 : 2; }\n",
    ),
    (
        "block-variable",
        "namespace legacy { extern \"C\" { inline const int *p() { extern int hv; return &hv; } } }\n",
        "namespace legacy { extern \"C\" { int hv = 3; } }\n\
         namespace legacy { inline bool same(const int *q) { return q == &hv; } }\n\
         int go() { return legacy::same(legacy::p()) ? 1 : 2; }\n",
    ),
    (
        "variable-directives",
        "namespace acme { inline int other() { return 0; } }\n\
         namespace legacy { extern \"C\" int hv; }\n",
        "namespace legacy { extern \"C\" { int hv = 1; } }\n\
         namespace legacy { inline int one() { return 0; } }\n\
         using namespace legacy;\nusing namespace acme;\n\
         int go() { return hv + one() + other(); }\n",
    ),
];

/// The program of a form: `header` is where the declarations are.
fn migrate(
    tag: &str,
    header: &str,
    form: (&str, &str, &str),
    flags: &[&str],
    opts: &[&str],
) -> Run {
    let (_, declared, body) = form;
    let main = format!(
        "#include \"{header}\"\n{}namespace legacy {{ int moves() {{ return 0; }} }}\n\
         int main() {{ return go() + legacy::moves(); }}\n",
        body.replace("PICK", PICK)
    );
    let text = format!("#pragma once\n{declared}");
    migrate_flags(flags, tag, &main, &[(header, &text)], "", opts)
}

/// Declared by a read-only header, the entity stays in every declaration and
/// the rest moves. In an owned header it moves with everything else, so
/// nothing about the entity itself keeps it. Each form returns another value
/// or does not build with GCC when only the definition moves.
#[test]
fn wp622_an_entity_a_dependency_declares_stays_whole() {
    for form in FORMS {
        for standard in STANDARDS {
            for (mode, options) in MODES {
                for (header, moves) in [("dep/d.h", false), ("d.h", true)] {
                    // Ordinary mode does not publish this one when the two
                    // directives name one namespace after it, whatever the
                    // linkage.
                    if moves && mode == "ordinary" && form.0 == "variable-directives" {
                        continue;
                    }
                    let owner = if moves { "owned" } else { "read-only" };
                    let tag = format!("wp622-{}-{}-{mode}-{owner}", form.0, &standard[5..]);
                    let run = migrate(&tag, header, form, &[standard], options);
                    assert_eq!(
                        (run.stop(), run.code),
                        ("refusal_free", 1),
                        "{tag}: {:?}",
                        run.summary
                    );
                    assert!(
                        run.patch.contains("+namespace acme { int moves()"),
                        "{tag}: {}",
                        run.patch
                    );
                    let line = form.2.lines().find(|l| l.contains("extern \"C\"")).unwrap();
                    let gone = run.patch.contains(&format!("\n-{line}"));
                    assert_eq!(gone, moves, "{tag}: {}", run.patch);
                    if let Some(codes) = gcc(&run, &tag, standard, &["m.cpp"]) {
                        assert_eq!(codes, [1, 1], "{tag}: {}", run.patch);
                    }
                }
            }
        }
    }
}

/// Which declaration a reader meets first does not decide: an owned one in
/// front of the read-only one, or behind it.
#[test]
fn wp622_the_order_of_the_declarations_does_not_decide() {
    let (_, declared, body) = FORMS[0];
    let dep = format!("#pragma once\n{declared}");
    let own = "#pragma once\nnamespace legacy { extern \"C\" constexpr int hv(int); }\n";
    for standard in STANDARDS {
        for (mode, options) in MODES {
            let patches = [["own.h", "dep/d.h"], ["dep/d.h", "own.h"]].map(|order| {
                let tag = format!("wp622-order-{}-{mode}-{}", &standard[5..], &order[0][..3]);
                let main = format!(
                    "#include \"{}\"\n#include \"{}\"\n{}\
                     namespace legacy {{ int moves() {{ return 0; }} }}\n\
                     int main() {{ return go() + legacy::moves(); }}\n",
                    order[0],
                    order[1],
                    body.replace("PICK", PICK)
                );
                let extra = [("dep/d.h", dep.as_str()), ("own.h", own)];
                let run = migrate_flags(&[standard], &tag, &main, &extra, "", options);
                assert_eq!((run.stop(), run.code), ("refusal_free", 1), "{tag}: {:?}", run.summary);
                assert!(!run.patch.contains("own.h"), "{tag}: {}", run.patch);
                if let Some(codes) = gcc(&run, &tag, standard, &["m.cpp"]) {
                    assert_eq!(codes, [1, 1], "{tag}: {}", run.patch);
                }
                run.patch.lines().filter(|l| l.starts_with('+')).collect::<Vec<_>>().join("\n")
            });
            assert_eq!(patches[0], patches[1], "{standard} {mode}");
        }
    }
}

/// A declaration at block scope is one of the namespace around the function
/// ([dcl.link]/7), and a read-only header can hold the only other one there.
/// GCC folded the comparison of the two addresses at `-O2`, and the program
/// returned 9 for 3 when the definition moved. It did so in either include
/// order, for a function and for a variable. In a member function, or with
/// the address and the comparison in two files, it returned 3.
#[test]
fn wp622_a_declaration_at_block_scope_counts_for_its_namespace() {
    let function = "inline int m() { int w(int); return w(3); }\n\
                    inline auto p() { int w(int); return &w; }";
    let member = "inline int m() { int w(int); return w(3); }\n\
                  struct S { static auto p() { int w(int); return &w; } };";
    let variable = "inline int m() { extern int w; return w; }\n\
                    inline const int *p() { extern int w; return &w; }";
    let own = "namespace legacy { extern \"C\" int w(int a) { return a; } }\n\
               namespace legacy { inline bool same(int (*f)(int)) { return f == &w; } }\n";
    let own_variable = "namespace legacy { extern \"C\" { int w = 3; } }\n\
                        namespace legacy { inline bool same(const int *q) { return q == &w; } }\n";
    let far = "namespace legacy { extern \"C\" int w(int); }\n\
               namespace legacy { inline bool same(int (*f)(int)) { return f == &w; } }\n\
               int far(int (*f)(int)) { return legacy::same(f); }\n";
    let define = "namespace legacy { extern \"C\" int w(int a) { return a; } }\n";
    let near = "int go() { return legacy::same(legacy::p()) ? legacy::m() : 9; }\n";
    let in_member = "int go() { return legacy::same(legacy::S::p()) ? legacy::m() : 9; }\n";
    let away = "int far(int (*f)(int));\nint go() { return far(legacy::p()) ? legacy::m() : 9; }\n";
    let programs = [
        ("function", function, own, near, None),
        ("variable", variable, own_variable, near, None),
        ("member", member, own, in_member, None),
        ("other-file", function, define, away, Some(far)),
    ];
    for (name, held, own, go, far) in programs {
        let dep = format!("#pragma once\nnamespace legacy {{ extern \"C\" {{ {held} }} }}\n");
        let include = "#include \"dep/d.h\"\n";
        for (order, top) in
            [("before", format!("{include}{own}")), ("after", format!("{own}{include}"))]
        {
            let main = format!(
                "{top}namespace legacy {{ int moves() {{ return 0; }} }}\n{go}\
                 int main() {{ return go() + legacy::moves(); }}\n"
            );
            let mut files = vec![("dep/d.h", dep.as_str())];
            files.extend(far.map(|text| ("b.cpp", text)));
            let mut units = vec!["m.cpp"];
            units.extend(far.map(|_| "b.cpp"));
            for standard in STANDARDS {
                for (mode, options) in MODES {
                    let tag = format!("wp622-block-{name}-{order}-{}-{mode}", &standard[5..]);
                    let run = migrate_flags(&[standard], &tag, &main, &files, "", options);
                    assert_eq!(
                        (run.stop(), run.code),
                        ("refusal_free", 3),
                        "{tag}: {:?}",
                        run.summary
                    );
                    assert!(
                        run.patch.contains("+namespace acme { int moves()"),
                        "{tag}: {}",
                        run.patch
                    );
                    assert!(
                        !run.patch.contains("\n-namespace legacy { extern"),
                        "{tag}: {}",
                        run.patch
                    );
                    if let Some(codes) = gcc(&run, &tag, standard, &units) {
                        assert_eq!(codes, [3, 3], "{tag}: {}", run.patch);
                    }
                }
            }
        }
    }
}

/// A read-only header already declares the function in the destination, and
/// the owned definition would join it. GCC returned 2 before and 1 after for
/// the constant and for the address. Ordinary mode leaves the definition and
/// moves the rest. A function that is only called is left too, though its
/// image would be the same program: a migration does not ask how the entity
/// is used. The judged control and the ladders publish nothing.
#[test]
fn wp622_a_definition_does_not_join_a_dependency_in_the_destination() {
    let programs = [
        ("called", "int", "int go() { return acme::hv(1) * legacy::hv(1); }\n", 1),
        ("address", "int", "int go() { return &acme::hv == &legacy::hv ? 1 : 2; }\n", 2),
        (
            "constant",
            "constexpr int",
            "template <class T, int V = acme::look(T{3})> int pick(int) { return 1; }\n\
             template <class T> int pick(...) { return 2; }\nint go() { return pick<int>(0); }\n",
            2,
        ),
    ];
    for (name, ty, body, with_gcc) in programs {
        let dep = format!(
            "#pragma once\nnamespace acme {{ extern \"C\" {ty} hv(int);\n\
             template <class T> constexpr int look(T t) {{ return hv(t); }} }}\n"
        );
        let main = format!(
            "#include \"dep/d.h\"\nnamespace legacy {{ extern \"C\" {ty} hv(int a) {{ return a; }} }}\n\
             namespace legacy {{ int moves() {{ return 0; }} }}\n{body}\
             int main() {{ return go() + legacy::moves(); }}\n"
        );
        for standard in STANDARDS {
            for (mode, options) in MODES {
                let tag = format!("wp622-join-{name}-{}-{mode}", &standard[5..]);
                let run =
                    migrate_flags(&[standard], &tag, &main, &[("dep/d.h", &dep)], "", options);
                assert_eq!(run.code, 1, "{tag}: {:?}", run.summary);
                if mode == "ordinary" {
                    assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
                    assert!(
                        run.patch.contains("+namespace acme { int moves()"),
                        "{tag}: {}",
                        run.patch
                    );
                    assert!(
                        !run.patch.contains("\n-namespace legacy { extern"),
                        "{tag}: {}",
                        run.patch
                    );
                } else {
                    assert!(run.patch.is_empty(), "{tag}: {}", run.patch);
                }
                if let Some(codes) = gcc(&run, &tag, standard, &["m.cpp"]) {
                    assert_eq!(codes, [with_gcc; 2], "{tag}: {}", run.patch);
                }
            }
        }
    }
}

/// Default arguments belong to a namespace, not to the entity. Where the two
/// namespaces move together, or one moves and the other is no destination,
/// the declarations share a namespace as before and nothing is held back.
#[test]
fn wp622_default_arguments_of_two_namespaces() {
    let declared =
        |ns: &str, n: i32| format!("namespace {ns} {{ extern \"C\" int hv(int = {n}); }}\n");
    for (name, dep, own, use_) in [
        (
            "together",
            String::new(),
            declared("legacy::a", 5) + &declared("legacy::b", 7),
            ["legacy::a", "legacy::b"],
        ),
        ("beside", declared("other", 7), declared("legacy", 5), ["legacy", "other"]),
    ] {
        let dep = format!("#pragma once\n{dep}");
        let main = format!(
            "#include \"dep/d.h\"\n{own}namespace {} {{ extern \"C\" int hv(int a) {{ return a; }} }}\n\
             int main() {{ return {}::hv() * 10 + {}::hv(); }}\n",
            use_[0], use_[0], use_[1]
        );
        for standard in STANDARDS {
            for (mode, options) in MODES {
                let tag = format!("wp622-default-{name}-{}-{mode}", &standard[5..]);
                let run =
                    migrate_flags(&[standard], &tag, &main, &[("dep/d.h", &dep)], "", options);
                assert_eq!(
                    (run.stop(), run.code),
                    ("refusal_free", 57),
                    "{tag}: {:?}",
                    run.summary
                );
                assert!(!run.patch.contains("\n namespace legacy"), "{tag}: {}", run.patch);
                assert!(run.patch.contains("\n+namespace acme"), "{tag}: {}", run.patch);
                if let Some(codes) = gcc(&run, &tag, standard, &["m.cpp"]) {
                    assert_eq!(codes, [57, 57], "{tag}: {}", run.patch);
                }
            }
        }
    }
}

/// An owned declaration was in the destination before the edit, and the
/// definition stays. The namespaces are those of the pre-image, so the
/// readers are verified. The judged control and the ladders propose to move
/// the definition too, which joins it to the namespace of the other
/// declaration. That image is refused, and they have no smaller one: nothing
/// is published.
#[test]
fn wp622_an_owned_declaration_in_the_destination() {
    let main = "namespace acme { extern \"C\" int hv(int);\n\
                inline int look() { return hv(1); } }\n\
                namespace legacy { extern \"C\" int hv(int a) { return a; } }\n\
                namespace legacy { int moves() { return 0; } }\n\
                int main() { return acme::look() + legacy::moves(); }\n";
    for standard in STANDARDS {
        let tag = format!("wp622-owned-destination-{}", &standard[5..]);
        let run = migrate_flags(&[standard], &tag, main, &[], "", &[]);
        assert_eq!((run.stop(), run.code), ("refusal_free", 1), "{:?}", run.summary);
        assert!(run.patch.contains("+namespace acme { int moves()"), "{}", run.patch);
        assert!(!run.patch.contains("\n-namespace legacy { extern"), "{}", run.patch);
        let last = rows(&run.summary, "rounds").last().unwrap();
        let gate = get_field(last, "publication").unwrap();
        assert_eq!(get_u64(gate, "unverified"), Some(0), "{gate:?}");
        if let Some(codes) = gcc(&run, &tag, standard, &["m.cpp"]) {
            assert_eq!(codes, [1, 1], "{tag}: {}", run.patch);
        }
        for (mode, options) in &MODES[..2] {
            let run = migrate_flags(&[standard], &format!("{tag}-{mode}"), main, &[], "", options);
            assert!(run.patch.is_empty(), "{mode}: {}", run.patch);
        }
    }
}

/// Both declarations are owned, and one macro opens the namespace of the
/// first by name and of the second by an argument. GCC built the image to 2
/// when only one of the two openings moved.
#[test]
fn wp622_two_owned_declarations_in_one_macro() {
    let main = format!(
        "#define OPEN namespace legacy\n\
         namespace legacy {{ struct N {{ int n; }};\n\
         template <class T> constexpr int hv(T) {{ return 9; }}\n\
         template <class T> constexpr int look(T t) {{ return hv(t); }} }}\n\
         #define BOTH(M) OPEN {{ extern \"C\" constexpr int hv(N); }} \\\n\
         namespace M {{ extern \"C\" constexpr int hv(N a) {{ return a.n; }} }}\n\
         BOTH(legacy)\n{PICK}int main() {{ return pick<legacy::N>(0); }}\n"
    );
    for standard in STANDARDS {
        for (mode, options) in MODES {
            let tag = format!("wp622-macro-{}-{mode}", &standard[5..]);
            let run = migrate_flags(&[standard], &tag, &main, &[], "", options);
            assert_eq!(run.code, 1, "{tag}: {:?}", run.summary);
            if let Some(codes) = gcc(&run, &tag, standard, &["m.cpp"]) {
                assert_eq!(codes, [1, 1], "{tag}: {}", run.patch);
            }
        }
    }
}
