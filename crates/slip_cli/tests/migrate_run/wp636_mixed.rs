//! WP-636. A database with several C++23 units and one of C++26, which no
//! verification can accept: the digest of its own function or of the library
//! that it includes is indeterminate, before the edits as after them.
//!
//! WAITS FOR WP-623. Every mover of the files that the C++26 unit reads stays,
//! and the run lists the unit with the cause and the number of its movers. The
//! unit then reads what it read before, and still it keeps the whole run from
//! publishing. Wanted: the C++23 units are published. That needs a rule for a
//! reader whose input did not change.
use super::wp438_judge::run_configured;
use super::wp463_ladders::{report, rows};
use super::*;
use std::process::Command;

const A_H: &str = "#pragma once\nnamespace legacy { int f(); int g(); }\n";
const A: &str = "#include \"a.h\"\nnamespace legacy { int f() { return 3; } }\n";
const MAIN: &str = "#include \"a.h\"\nint r();
int main() { return legacy::f() + legacy::g() + r(); }\n";
const SHARED: &str = "#pragma once\nnamespace legacy { inline int s() { return 5; } }\n";
/// What the front end cannot digest. No other compiler of this suite has it.
const REFLECT: &str = "#ifdef REFLECT\nstatic_assert(^^int == ^^int);\n#endif\n";

/// The C++26 unit has only movers of its own, it uses one of the C++23 units,
/// or it shares a header with one of them. Last, the movers in what it reads.
const VARIANTS: [(&str, &str, &str, u64); 3] = [
    ("own", "", "7", 1),
    ("uses", "#include \"a.h\"\n", "f() + 4", 3),
    ("shared", "#include \"s.h\"\n", "s() + 2", 2),
];

struct Mixed {
    root: case_scratch::Scratch,
    summary: Value,
}

/// `before` and `inside` are what the C++26 unit has before its declarations
/// and in its function. `arguments` are those of its compiler.
fn mixed(tag: &str, variant: usize, before: &str, inside: &str, arguments: &[String]) -> Mixed {
    let (name, include, value, _) = VARIANTS[variant];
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
    let summary = run_configured(&root, "", MAIN, "", &files, &["--judged-control"], |db| {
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
    Mixed { root, summary }
}

impl Mixed {
    /// Nothing is published, and the C++26 unit is why, before and after all
    /// that it reads stays. Gives the findings of that reader.
    fn waits(&self, variant: usize) -> &[Value] {
        let control = report(&self.summary).get("judged_control").unwrap();
        assert_eq!(get_str(&self.summary, "stop_reason"), Some("rejected"), "{:?}", self.summary);
        assert_eq!(get_str(control, "forward_stop"), Some("nothing_to_propose"));
        assert_eq!(get_u64(control, "judgments"), Some(1));
        let [stay] = rows(control, "stays") else { panic!("{control:?}") };
        let held = VARIANTS[variant].3;
        assert_eq!(rows(stay, "units").len() as u64, held, "{stay:?}");
        let [file] = rows(stay, "files") else { panic!("{stay:?}") };
        let [main, reason, why] = ["main", "reason", "why"].map(|k| get_str(file, k).unwrap());
        assert!(main.ends_with("/r.cpp") && reason == "unverifiable", "{file:?}");
        assert_eq!(get_u64(file, "held"), Some(held));
        let line = format!("stays all that {main} reads: {held} mover(s) held back, {why}\n");
        let text = fs::read_to_string(self.root.join("stdout")).unwrap();
        assert!(text.contains(&line), "{text}");
        let patch = fs::read_to_string(self.root.join("final.patch")).unwrap_or_default();
        assert!(patch.is_empty(), "{patch}");
        let [reader] = rows(control.get("unpublished").unwrap(), "readers") else {
            panic!("{control:?}")
        };
        assert!(get_str(reader, "main").unwrap().ends_with("/r.cpp"));
        let rows = rows(reader, "rows");
        assert!(rows.iter().all(|row| get_str(row, "reason") == Some("unverified")), "{rows:?}");
        rows
    }

    /// The program from the sources. `compile` gives the command for a unit.
    fn code(&self, compile: impl Fn(&str) -> Command, mut link: Command) -> Option<i32> {
        let objects = ["a", "b", "m", "r"].map(|unit| {
            let object = self.root.join(unit).with_extension("o");
            let mut compiler = compile(unit);
            compiler.arg("-c").arg(self.root.join("src").join(unit).with_extension("cpp"));
            let out = compiler.arg("-o").arg(&object).output().unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            object
        });
        let out = link.args(objects).arg("-o").arg(self.root.join("prog")).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        proc::program(self.root.join("prog")).status().unwrap().code()
    }
}

/// The reflection is in the unit's own function.
#[test]
fn wp636_waits_for_wp623_a_reflecting_unit_keeps_the_others_from_publishing() {
    let compiler = oracle::oracle().as_command_word().to_str().unwrap().to_owned();
    let arguments = [&*compiler, "-std=c++26", "-freflection", "-DREFLECT"].map(String::from);
    for variant in 0..VARIANTS.len() {
        let run = mixed("own-reflection", variant, "", REFLECT, &arguments);
        let [row] = run.waits(variant) else { panic!("{:?}", run.summary) };
        let evidence = row.get("evidence").unwrap();
        assert_eq!(get_str(evidence, "kind"), Some("Indeterminate"));
        for image in ["pre", "post"] {
            let what = get_str(evidence.get(image).unwrap(), "what");
            assert_eq!(what, Some("unsupported ExprKind/CXXReflectExpr"), "{image}");
        }
        let compile = |unit: &str| {
            let mut clang = oracle::oracle().link();
            clang.arg(if unit == "r" { "-std=c++26" } else { "-std=c++23" });
            clang
        };
        assert_eq!(run.code(compile, oracle::oracle().link()), Some(14));
    }
}

/// The unit includes `<meta>`. One construct of the library that has no digest
/// leaves every function of the unit without one, those of the project too.
///
/// A MANUAL CHECK: no hosted job has that library, so there this test passes
/// without a look at anything. `SLIP_GCC16_ROOT` is the root of an unpacked
/// GCC 16.1 for x86-64 Linux.
#[test]
fn wp636_waits_for_wp623_a_unit_with_meta_keeps_the_others_from_publishing() {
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
        let run = mixed("meta", variant, "#include <meta>\n", "", &arguments);
        for row in run.waits(variant) {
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
        assert_eq!(run.code(new, new("r")), Some(14));
    }
}
