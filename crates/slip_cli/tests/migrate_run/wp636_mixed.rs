//! WP-636. A database with several C++23 units and one of C++26, which no
//! verification can accept: the digest of its own function or of the library
//! that it includes is indeterminate, before the edits as after them.
//!
//! Every mover of the files that the C++26 unit reads stays, and the run lists
//! the unit with the cause and the number of its movers. No edit reaches the
//! unit then, so it is `unchanged` (WP-623), and the rest of the C++23 units is
//! published. If the unit reads the header that they all have, nothing is left.
//!
//! The comparison of what is emitted (WP-713) needs the unit's own compiler. One
//! that does not take the command says for no image what the unit reads, so
//! nothing is published without `--publish-unconfirmed`. That is a limit.
use super::refused::{NO_REFLECTION, refused_for};
use super::wp438_judge::run_to_end;
use super::wp463_ladders::{report, rows};
use super::wp584_operators::write_image;
use super::*;
use std::process::Command;

const A_H: &str = "#pragma once\nnamespace legacy { int f(); int g(); }\n";
const A: &str = "#include \"a.h\"\nnamespace legacy { int f() { return 3; } }\n";
const MAIN: &str = "#include \"a.h\"\nint r();
int main() { return legacy::f() + legacy::g() + r(); }\n";
const SHARED: &str = "#pragma once\nnamespace legacy { inline int s() { return 5; } }\n";
/// A reflection that has no digest: the null reflection. No other compiler of
/// this suite has the construct.
const REFLECT: &str = "#ifdef REFLECT\nconstexpr decltype(^^int) none{};\n\
    static_assert(none == none);\n#endif\n";
/// A reflection that has one.
const DIGESTED: &str = "#ifdef REFLECT\nstatic_assert(^^int == ^^int);\n#endif\n";

/// A name, what the C++26 unit includes, and the value of its function. Then the
/// movers in what it reads, which stay, and the files that are published.
type Variant =
    (&'static str, &'static str, &'static str, &'static [&'static str], &'static [&'static str]);

/// The C++26 unit has only movers of its own, it uses one of the C++23 units,
/// or it shares a header with one of them.
const VARIANTS: [Variant; 3] = [
    ("own", "", "7", &["legacy::q()"], ALL),
    ("uses", "#include \"a.h\"\n", "f() + 4", &["legacy::f()", "legacy::g()", "legacy::q()"], &[]),
    ("shared", "#include \"s.h\"\n", "s() + 2", &["legacy::q()", "legacy::s()"], ALL),
];
const ALL: &[&str] = &["a.cpp", "a.h", "b.cpp", "m.cpp"];

struct Mixed {
    root: case_scratch::Scratch,
    code: i32,
    summary: Value,
}

/// `before` and `inside` are what the C++26 unit has before its declarations
/// and in its function. `arguments` are those of its compiler. `release`: the
/// run has the option that publishes the unit unconfirmed.
fn mixed(
    (tag, release): (&str, bool),
    variant: usize,
    (before, inside): (&str, &str),
    arguments: &[String],
) -> Mixed {
    let (name, include, value, ..) = VARIANTS[variant];
    let root = test_root(&format!("wp636-mixed-{tag}-{name}"));
    let r = format!(
        "{before}{include}namespace legacy {{ inline int q() {{\n{inside}return {value}; }} }}
int r() {{ return legacy::q(); }}\n"
    );
    let b = if name == "shared" {
        "#include \"a.h\"\n#include \"s.h\"\nnamespace legacy { int g() { return s() - 1; } }\n"
    } else {
        "#include \"a.h\"\nnamespace legacy { int g() { return f() + 1; } }\n"
    };
    let files = [("a.h", A_H), ("s.h", SHARED), ("a.cpp", A), ("b.cpp", b), ("r.cpp", &r)];
    let option = format!("--publish-unconfirmed={}", root.join("src/r.cpp").display());
    let options = ["--judged-control", &option];
    let options = (if release { &options[..] } else { &options[..1] }, "c++20");
    let (code, _, summary) = run_to_end(&root, "", MAIN, "", &files, options, |db| {
        let raw = fs::read_to_string(db).unwrap();
        let lines = raw.lines().map(|line| {
            if !line.contains("/r.cpp\"") {
                return line.replace("\"-std=c++20\"", "\"-std=c++23\"");
            }
            let (head, rest) = line.split_once("\"arguments\": [").unwrap();
            let (_, rest) = rest.split_once("\"-std=c++20\"").unwrap();
            format!("{head}\"arguments\": [\"{}\"{rest}", arguments.join("\", \""))
        });
        fs::write(db, lines.collect::<Vec<_>>().join("\n")).unwrap();
    });
    Mixed { root, code, summary }
}

impl Mixed {
    /// The C++26 unit refuses the first image. All that it reads stays, no more
    /// than that, and what is left is published. Gives the rows of the first
    /// image and those that no longer count.
    fn publishes(&self, variant: usize) -> [&[Value]; 2] {
        let control = report(&self.summary).get("judged_control").unwrap();
        let (_, _, _, kept, published) = VARIANTS[variant];
        let held = kept.len() as u64;
        let stop = if published.is_empty() { "base_verified" } else { "refusal_free" };
        assert_eq!(get_str(&self.summary, "stop_reason"), Some(stop), "{:?}", self.summary);
        assert_eq!(get_u64(control, "judgments"), Some(1));
        let [stay] = rows(control, "stays") else { panic!("{control:?}") };
        let units = rows(stay, "units").iter();
        let mut names: Vec<_> = units.map(|unit| get_str(unit, "name").unwrap()).collect();
        names.sort_unstable();
        assert_eq!(names, kept, "{stay:?}");
        let [file] = rows(stay, "files") else { panic!("{stay:?}") };
        let [main, reason, why] = ["main", "reason", "why"].map(|k| get_str(file, k).unwrap());
        assert!(main.ends_with("/r.cpp") && reason == "unverifiable", "{file:?}");
        assert_eq!(get_u64(file, "held"), Some(held));
        let line = format!("stays all that {main} reads: {held} mover(s) held back, {why}\n");
        let text = fs::read_to_string(self.root.join("stdout")).unwrap();
        assert!(text.contains(&line), "{text}");
        let patch = fs::read_to_string(self.root.join("final.patch")).unwrap_or_default();
        let files = patch.lines().filter_map(|line| line.strip_prefix("+++ "));
        let mut files: Vec<_> = files.map(|path| path.rsplit('/').next().unwrap()).collect();
        files.sort_unstable();
        assert_eq!(files, published, "{patch}");
        let [first] = rows(stay.get("unpublished").unwrap(), "readers") else { panic!("{stay:?}") };
        let [last] = rows(control, "overruled") else { panic!("{control:?}") };
        for reader in [first, last] {
            assert!(get_str(reader, "main").unwrap().ends_with("/r.cpp"), "{reader:?}");
        }
        let first = rows(first, "rows");
        assert!(first.iter().all(|row| get_str(row, "reason") == Some("unverified")), "{first:?}");
        [first, rows(last, "rows")]
    }

    /// Nothing is published, and the run names the C++26 unit, the error of its
    /// compiler and the option.
    fn names_what_its_compiler_says(&self) {
        let main = self.root.join("src/r.cpp").display().to_string();
        let text = fs::read_to_string(self.root.join("stdout")).unwrap();
        let line = text.lines().find(|l| l.starts_with(&format!("not confirmed {main}: ")));
        let line = line.unwrap_or_else(|| panic!("{text}"));
        assert!(line.contains("the files the compiler reads: does not compile: "), "{line}");
        let end =
            format!("; nothing is published, --publish-unconfirmed={main} publishes it as it is");
        assert!(line.contains("-freflection") && line.ends_with(&end), "{line}");
        let patch = fs::read_to_string(self.root.join("final.patch")).unwrap_or_default();
        assert_eq!(patch, "", "{text}");
    }

    /// The program returns 14 from the sources and, if something is published,
    /// from the image. `compile` gives the command for a unit.
    fn has_its_value(&self, compile: impl Fn(&str) -> Command, link: impl Fn() -> Command) {
        let src = self.root.join("src");
        let mut trees = vec![src.clone()];
        if get_str(&self.summary, "stop_reason") == Some("refusal_free") {
            let image = write_image(&self.root, get_str(&self.summary, "overlay").unwrap());
            for name in ["a.h", "s.h", "a.cpp", "b.cpp", "m.cpp", "r.cpp"] {
                if !image.join(name).exists() {
                    fs::copy(src.join(name), image.join(name)).unwrap();
                }
            }
            trees.push(image);
        }
        for tree in trees {
            let objects = ["a", "b", "m", "r"].map(|unit| {
                let object = self.root.join(unit).with_extension("o");
                let mut compiler = compile(unit);
                compiler.arg("-c").arg(tree.join(unit).with_extension("cpp"));
                let out = compiler.arg("-o").arg(&object).output().unwrap();
                assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
                object
            });
            let out = link().args(objects).arg("-o").arg(self.root.join("prog")).output().unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            let code = proc::program(self.root.join("prog")).status().unwrap().code();
            assert_eq!(code, Some(14), "{}", tree.display());
        }
    }
}

/// The reflection is in the unit's own function. Clang 19 does not take the
/// command. The movers that the unit reads stay, and by the front end's list no
/// edit reaches it then, but its compiler gives no list. A LIMIT: the rest is
/// published only with the option. Without it the run says so. Where the unit
/// reads all that moves, no edit is left and there is nothing to ask.
#[test]
fn wp636_a_reflecting_unit_holds_back_only_what_it_reads() {
    let _back_out = back_out::back_out();
    let compiler = oracle::oracle().as_command_word().to_str().unwrap().to_owned();
    let arguments = [&*compiler, "-std=c++26", "-freflection", "-DREFLECT"].map(String::from);
    for (variant, (.., published)) in VARIANTS.iter().enumerate() {
        let run = |tag, release| mixed((tag, release), variant, ("", REFLECT), &arguments);
        let nothing_left = published.is_empty();
        let alone = run("own-reflection-alone", false);
        assert_eq!(alone.code, 0, "{:?}", alone.summary);
        if nothing_left {
            alone.publishes(variant);
        } else {
            alone.names_what_its_compiler_says();
        }
        let run = run("own-reflection", true);
        assert_eq!(run.code, if nothing_left { 0 } else { 5 }, "{:?}", run.summary);
        let [[first], [last]] = run.publishes(variant) else { panic!("{:?}", run.summary) };
        for evidence in [first.get("evidence").unwrap(), last] {
            assert_eq!(get_str(evidence, "kind"), Some("Indeterminate"));
            for image in ["pre", "post"] {
                let what = get_str(evidence.get(image).unwrap(), "what");
                assert_eq!(what, Some("unsupported Reflectee/Null"), "{image}");
            }
        }
        run.has_its_value(clang, || oracle::oracle().link());
    }
}

/// The command for a unit without its reflection.
fn clang(unit: &str) -> Command {
    let mut clang = oracle::oracle().link();
    clang.arg(if unit == "r" { "-std=c++26" } else { "-std=c++23" });
    clang
}

/// A reflection of a type has a digest (WP-772), so the unit is verified and
/// holds nothing back: every mover moves, in each of the three programs.
#[test]
fn wp636_a_unit_that_reflects_a_type_holds_back_nothing() {
    // digest accepts: see WP-1063.
    let refused = refused_for(NO_REFLECTION);
    let compiler = oracle::oracle().as_command_word().to_str().unwrap().to_owned();
    let arguments = [&*compiler, "-std=c++26", "-freflection", "-DREFLECT"].map(String::from);
    for (variant, (name, ..)) in VARIANTS.iter().enumerate() {
        let run = mixed(("own-reflection-digested", false), variant, ("", DIGESTED), &arguments);
        assert_eq!(get_str(&run.summary, "stop_reason"), Some("refusal_free"), "{:?}", run.summary);
        let control = report(&run.summary).get("judged_control").unwrap();
        assert!(rows(control, "stays").is_empty(), "{control:?}");
        let patch = fs::read_to_string(run.root.join("final.patch")).unwrap();
        let files = patch.lines().filter_map(|line| line.strip_prefix("+++ "));
        let mut files: Vec<_> = files.map(|path| path.rsplit('/').next().unwrap()).collect();
        files.sort_unstable();
        let mut all = [ALL, &["r.cpp"]].concat();
        all.extend((*name == "shared").then_some("s.h"));
        assert_eq!(files, all, "{patch}");
        run.has_its_value(clang, || oracle::oracle().link());
    }
    refused.runs(3);
}

/// The unit includes `<meta>`. One construct of the library that has no digest
/// leaves every function of the unit without one, those of the project too.
///
/// A MANUAL CHECK: no hosted job has that library, so there this test passes
/// without a look at anything. `SLIP_GCC16_ROOT` is the root of an unpacked
/// GCC 16.1 for x86-64 Linux.
#[test]
fn wp636_a_unit_with_meta_holds_back_only_what_it_reads() {
    let Some(gcc) = std::env::var_os("SLIP_GCC16_ROOT").map(PathBuf::from) else {
        eprintln!("skipped: SLIP_GCC16_ROOT names no GCC 16.1");
        return;
    };
    let compiler = gcc.join("usr/local/bin/g++");
    let library = gcc.join("usr/local/include/c++/16.1.0");
    let mut arguments = vec![compiler.display().to_string()];
    arguments.extend(["-std=c++26", "-freflection", "-nostdinc++"].map(String::from));
    for dir in [&library, &library.join("x86_64-linux-gnu")] {
        arguments.extend(["-isystem".into(), dir.display().to_string()]);
    }
    for variant in 0..VARIANTS.len() {
        let run = mixed(("meta", false), variant, ("#include <meta>\n", ""), &arguments);
        assert_eq!(run.code, 0, "{:?}", run.summary);
        let [first, _] = run.publishes(variant);
        for row in first {
            let evidence = row.get("evidence").unwrap();
            assert!(get_str(evidence, "kind").unwrap().ends_with("Indeterminate"), "{evidence:?}");
            let what = ["pre", "post"].map(|i| get_str(evidence.get(i).unwrap(), "what").unwrap());
            assert_eq!(what[0], what[1], "the same cause before and after: {evidence:?}");
        }
        let new = |unit: &str| {
            let mut command = proc::program(&compiler);
            command.arg(format!("-Wl,-rpath,{}", gcc.join("usr/local/lib64").display()));
            let c26 = ["-std=c++26", "-freflection"];
            command.args(if unit == "r" { &c26[..] } else { &["-std=c++23"] });
            command
        };
        run.has_its_value(new, || new("r"));
    }
}
