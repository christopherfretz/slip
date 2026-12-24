//! WP-631, `spec/verify.md` §4 step 1b: `slip rename` of a program in which
//! an instantiated class defines a friend that is declared outside it too.
//! The program is refused whatever is renamed, wrong image or right, and
//! nothing is written.
//!
//! In the wrong ones the new name finds a candidate that asks for the class,
//! which so defines its friend earlier. What is called stays the same, and 7
//! becomes 50.
use super::{Tree, oracle, proc, run_bounded};

struct Program {
    name: &'static str,
    /// Relative paths and texts; all but [`HEADER`] are compiled.
    files: Vec<(&'static str, String)>,
    /// The qualified name renamed, and its new last name.
    from: &'static str,
    to: &'static str,
    /// What the rename writes, as replacements in every file.
    edits: &'static [(&'static str, &'static str)],
    /// The friend, as the finding names it.
    friend: &'static str,
    /// The exits before and after, the same at each of [`ALL`].
    clang: (i32, i32),
    gcc: (i32, i32),
}

const HEADER: &str = "src/s.h";
const ALL: [&str; 3] = ["c++17", "c++20", "c++23"];

/// `Inj<T>` defines the `flag` that `Tag` declares.
const INJ: &str = "struct Tag { friend constexpr int flag(Tag); };\n\
    template <class T> struct Inj { friend constexpr int flag(Tag) { return 1; } };\n";
const ANY: &str = "struct A { template <class T> A(T) { } };\n";

/// 7 when `flag` is not defined at `late`, else 50.
fn reads(class: &str) -> String {
    format!(
        "extern int late; int look() {{ return late; }}\nint early = look();\n\
         int late = flag(Tag{{}});\nint z = sizeof({class});\n\
         int main() {{ return early == 0 ? 7 : 50; }}\n"
    )
}

/// Renames that change the program's value.
fn wrong() -> Vec<Program> {
    // The class is asked for from the same place in both images, a member of
    // `Via<int>`; where `Via<int>` is asked for differs.
    let via = |size: &str| {
        format!(
            "template <class T> struct Via {{ char a[{size}]; }};\n\
             namespace o {{ struct E {{ int v; }}; inline int mark(const Via<int>&) {{ return 1; }} }}\n\
             {ANY}inline int f(A) {{ return 0; }}\n"
        )
    };
    let call = "int x = f(o::E{});\n";
    let f = |name, text: String, clang| Program {
        name,
        files: vec![("src/a.cpp", text)],
        from: "f",
        to: "mark",
        edits: &[("int f(A)", "int mark(A)"), ("= f(o::E{})", "= mark(o::E{})")],
        friend: "flag(Tag)",
        clang,
        gcc: (7, 50),
    };
    vec![
        f(
            "candidate",
            format!(
                "{INJ}{ANY}namespace o {{ struct E {{ int v; }}; \
                 inline int mark(const Inj<int>&) {{ return 1; }} }}\n\
                 inline int f(A) {{ return 0; }}\n{call}{}",
                reads("Inj<int>")
            ),
            (7, 50),
        ),
        f("via", format!("{INJ}{}{call}{}", via("sizeof(Inj<T>)"), reads("Via<int>")), (7, 50)),
        // Wrong with g++ only: clang makes the body of `body<int>`, and with
        // it the class, at `u` in both images; g++ makes the body where its
        // value is needed.
        f(
            "body",
            format!(
                "{INJ}template <class T> constexpr int body(T) {{ return sizeof(Inj<T>) ? 1 : 2; }}\n\
                 {}inline int u() {{ return body(0); }}\n{call}{}",
                via("body(T{})"),
                reads("Via<int>")
            ),
            (50, 50),
        ),
        // The friend itself: the call that reads it asks for the class.
        Program {
            name: "friend",
            files: vec![(
                "src/a.cpp",
                format!(
                    "template <class T> struct Inj;\nnamespace o {{ struct B {{ }}; \
                     inline int mark(const Inj<int>&) {{ return 1; }} }}\n{}{}",
                    INJ.replace("struct Tag {", "struct Tag : o::B {"),
                    reads("Inj<int>")
                ),
            )],
            from: "flag",
            to: "mark",
            edits: &[("flag(", "mark(")],
            friend: "flag(Tag)",
            clang: (7, 50),
            gcc: (7, 50),
        },
    ]
}

/// Right renames, refused all the same: a known loss, with the cause
/// `effects/injected-friend`. They are the programs
/// of `wp119_friend_redeclared_both_orders_end_to_end` and
/// `wp119_friend_over_two_observers_end_to_end` (`slip_refactor`), with a
/// `main`.
fn lost() -> Vec<Program> {
    let renamed = |name, files| Program {
        name,
        files,
        from: "n::f",
        to: "g",
        edits: &[
            ("friend void f(", "friend void g("),
            ("; void f(", "; void g("),
            ("\nvoid f(", "\nvoid g("),
            ("friend int f(", "friend int g("),
            ("\nint f(", "\nint g("),
            ("{ f(s)", "{ g(s)"),
            ("return f(s)", "return g(s)"),
        ],
        friend: "n::f(n::S<int>)",
        clang: (7, 7),
        gcc: (7, 7),
    };
    let one = |order: &str| {
        let text = format!(
            "namespace n {{ template <class T> struct S {{ friend void f(S) {{}} }};\n\
             {order} void u() {{ f(s); }} }}\nint main() {{ n::u(); return 7; }}\n"
        );
        vec![("src/a.cpp", text)]
    };
    let two = |other: &str| {
        vec![
            (
                HEADER,
                "namespace n { template <class T> struct S { friend int f(S) { return 0; } };\n\
                 int f(S<int>); }\n"
                    .to_owned(),
            ),
            ("src/a.cpp", "#include \"s.h\"\n".to_owned()),
            (
                "src/b.cpp",
                format!(
                    "#include \"s.h\"\n{other}int u() {{ n::S<int> s; return f(s); }}\n\
                     int main() {{ return 7 + u(); }}\n"
                ),
            ),
        ]
    };
    vec![
        renamed("after", one("S<int> s; void f(S<int>);")),
        renamed("before", one("void f(S<int>); S<int> s;")),
        renamed("two", two("template <class T> int f(T) { return 1; }\n")),
        renamed("alone", two("")),
    ]
}

/// `p` written to a tree, with its database at `std`.
fn tree(p: &Program, std: &str) -> Tree {
    let tree = Tree::new(&format!("wp631-{}-{std}", p.name));
    for (path, text) in &p.files {
        tree.write(path, text);
    }
    let units: Vec<&str> = p.files.iter().map(|(f, _)| *f).filter(|f| *f != HEADER).collect();
    tree.db(&units);
    tree.write("cdb.json", &tree.read("cdb.json").replace("c++17", std));
    tree
}

fn refused(programs: &[Program]) {
    for p in programs {
        for std in ALL {
            let name = p.name;
            let tree = tree(p, std);
            let args = ["rename", "--db", "cdb.json", "--from", p.from, "--to", p.to];
            let more = ["--owned", "src", "--store", "store", "-j", "1", "--write"];
            let out = tree.slip(&[&args[..], &more[..]].concat());
            assert_eq!(out.code(), Some(1), "{name} {std}: {out:?}");
            assert!(out.has_line("state not_verified"), "{name} {std}: {out:?}");
            // One observer, and this finding alone.
            let row = format!("finding side_effect_unplaced {}::<injected_friend>: 1 ", p.friend);
            let text = format!("{}{}", out.stdout, out.stderr);
            assert_eq!(text.matches(&row).count(), 1, "{name} {std}: {text}");
            assert_eq!(text.matches("finding ").count(), 1, "{name} {std}: {text}");
            for (path, before) in &p.files {
                assert_eq!(&tree.read(path), before, "{name} {std} {path}");
            }
        }
    }
}

#[test]
fn wp631_a_rename_that_instantiates_the_class_earlier() {
    refused(&wrong());
}

#[test]
fn wp631_right_renames_that_the_rule_costs() {
    refused(&lost());
}

/// The exits before and after, compiled as `compiler` compiles and links.
fn exits(
    programs: &[Program],
    compiler: impl Fn() -> std::process::Command,
    want: impl Fn(&Program) -> (i32, i32),
) {
    for p in programs {
        for std in ALL {
            let run = |after: bool| {
                let tree = tree(p, std);
                let mut c = compiler();
                c.env("TMPDIR", tree.path("")).current_dir(tree.path(""));
                c.args([&format!("-std={std}"), "-w", "-o", "m"]);
                for (path, before) in &p.files {
                    let mut text = before.clone();
                    if after {
                        for (old, new) in p.edits {
                            text = text.replace(old, new);
                        }
                    }
                    tree.write(path, &text);
                    if *path != HEADER {
                        c.arg(path);
                    }
                }
                let out = run_bounded(c);
                assert_eq!(out.code(), Some(0), "{} {std}: {out:?}", p.name);
                run_bounded(proc::built(&tree.path("m"))).code().unwrap()
            };
            assert_eq!((run(false), run(true)), want(p), "{} {std}", p.name);
        }
    }
}

fn all() -> Vec<Program> {
    wrong().into_iter().chain(lost()).collect()
}

/// g++ finds the linker by PATH.
fn linking(gcc: &oracle::Subject) -> std::process::Command {
    let mut c = gcc.command();
    c.env("PATH", std::env::var_os("PATH").unwrap());
    c
}

#[test]
fn wp631_the_values_with_clang() {
    exits(&all(), || oracle::oracle().link(), |p| p.clang);
}

/// The rename that only g++ builds to another value.
#[test]
fn wp631_the_value_that_only_gcc_changes() {
    let gccs = oracle::find_gcc_versions("wp631_the_value_that_only_gcc_changes");
    let mut programs = wrong();
    programs.retain(|p| p.clang.0 == p.clang.1);
    assert_eq!(programs.len(), 1);
    for gcc in &gccs {
        exits(&programs, || linking(gcc), |p| p.gcc);
    }
}

/// Real PATH trial: when `g++-13` or `g++-14` (and fallback `g++`) is removed
/// from `PATH`, the test still passes locally and prints one canonical skip
/// line naming the test and compiler (`<test>: skipped: missing compiler <cc>`).
#[test]
fn missing_gcc_versions_on_path_print_canonical_skip_lines() {
    for compiler in ["g++-13", "g++-14"] {
        let dir =
            crate::case_scratch::Scratch::in_test_root_or_temp(&format!("wp631-no-{compiler}"))
                .unwrap();
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        if let Some(path) = std::env::var_os("PATH") {
            for entry_dir in std::env::split_paths(&path) {
                let Ok(entries) = std::fs::read_dir(entry_dir) else { continue };
                for entry in entries.flatten() {
                    let name = entry.file_name();
                    if name == compiler || name == "g++" {
                        continue;
                    }
                    let dst = bin.join(&name);
                    if !dst.exists() {
                        let _ = std::os::unix::fs::symlink(entry.path(), &dst);
                    }
                }
            }
        }
        let out = proc::program(std::env::current_exe().unwrap())
            .env("PATH", &bin)
            .args(["wp631::wp631_the_value_that_only_gcc_changes", "--exact"])
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{compiler}: stdout={stdout}\nstderr={stderr}");
        let suffix = format!(": skipped: missing compiler {compiler}");
        let lines: Vec<_> = stderr.lines().filter(|l| l.ends_with(&suffix)).collect();
        assert!(
            lines.len() == 1 && lines[0].contains("wp631_the_value_that_only_gcc_changes"),
            "{compiler}: expected one canonical skip line on stderr:\nlines={lines:?}\nstdout={stdout}\nstderr={stderr}"
        );
    }
}

#[test]
#[ignore = "needs g++-13/g++-14; run after a change of a program"]
fn wp631_the_values_with_gcc() {
    let gccs = oracle::find_gcc_versions("wp631_the_values_with_gcc");
    assert!(!gccs.is_empty(), "g++-13 or g++-14 on PATH");
    for gcc in &gccs {
        exits(&all(), || linking(gcc), |p| p.gcc);
    }
}
