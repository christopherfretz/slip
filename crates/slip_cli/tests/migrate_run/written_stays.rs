//! WP-919. A reader that no verification can accept, and an edit in a file it
//! reads that no unit declared there explains: what the edit is written for
//! stays, and the rest is published.
//!
//! `r.cpp` is that reader. It has a reflection without a digest, before the
//! edits as after them. The rule moves `legacy` to `acme`, and what is under
//! `dep/` is read-only.
use super::wp438_judge::run_to_end;
use super::wp463_ladders::{report, rows};
use super::wp584_operators::write_image;
use super::wp636_stays::gccs;
use super::*;

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];
/// The null reflection has no digest. The compilers that take the values do not
/// have `REFLECT`.
const REFLECT: &str = "#ifdef REFLECT\nconstexpr decltype(^^int) none{};\n\
    static_assert(none == none);\n#endif\n";
const A_H: &str = "#pragma once\nnamespace legacy { int f(); }\n";
const B_H: &str = "#pragma once\nnamespace legacy { int g(); }\n";
const B: &str = "#include \"b.h\"\nint legacy::g() { return 4; }\n";
const MAIN: &str = "#include \"b.h\"\nint a();\nint r();
int main() { return legacy::g() + a() + r(); }\n";

type Files<'a> = &'a [(&'a str, &'a str)];

struct Ran {
    root: case_scratch::Scratch,
    code: i32,
    text: String,
    summary: Value,
    patch: String,
}

/// Runs `m.cpp` with `files` in the closed world, with the option that
/// publishes `r.cpp` though its compiler does not take its command. A unit gets
/// the `flags` listed for it. The program returns the same before and after,
/// with every compiler and at every standard.
fn run(tag: &str, standard: &str, files: Files, flags: Files, value: i32) -> Ran {
    run_with(tag, standard, files, flags, &["--closed-world"], value)
}

fn run_with(
    tag: &str,
    standard: &str,
    files: Files,
    flags: Files,
    options: &[&str],
    value: i32,
) -> Ran {
    let root = test_root(&format!("written-{tag}-{standard}"));
    let main = files.iter().find(|f| f.0 == "m.cpp").map_or(MAIN, |f| f.1);
    let extra: Vec<_> = files.iter().filter(|f| f.0 != "m.cpp").copied().collect();
    let release: Vec<_> = files
        .iter()
        .filter(|f| f.1.contains(REFLECT))
        .map(|f| format!("--publish-unconfirmed={}", root.join("src").join(f.0).display()))
        .collect();
    let mut all = vec!["--judged-control"];
    all.extend(options);
    all.extend(release.iter().map(String::as_str));
    let (code, text, summary) =
        run_to_end(&root, "", main, "", &extra, (&all, standard), |db| {
            let raw = fs::read_to_string(db).unwrap();
            let lines = raw.lines().map(|line| {
                let mut line = line.to_owned();
                let of = |unit: &str| line.contains(&format!("/{unit}\""));
                let mut with = String::new();
                for (_, flag) in flags.iter().filter(|f| of(f.0)) {
                    with.push_str(&format!("\"{flag}\", "));
                }
                if files.iter().any(|f| f.1.contains(REFLECT) && of(f.0)) {
                    line = line.replace(&format!("\"-std={standard}\""), "\"-std=c++26\"");
                    with.push_str("\"-freflection\", \"-DREFLECT\", ");
                }
                line.replacen("\"-c\"", &format!("{with}\"-c\""), 1)
            });
            fs::write(db, lines.collect::<Vec<_>>().join("\n")).unwrap();
        });
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let ran = Ran { root, code, text, summary, patch };
    ran.returns(files, flags, value);
    ran
}

impl Ran {
    fn stop(&self) -> &str {
        get_str(&self.summary, "stop_reason").unwrap()
    }

    fn control(&self) -> &Value {
        report(&self.summary).get("judged_control").unwrap()
    }

    fn returns(&self, files: Files, flags: Files, value: i32) {
        let src = self.root.join("src");
        let mut trees = vec![src.clone()];
        if !self.patch.is_empty() {
            let image = write_image(&self.root, get_str(&self.summary, "overlay").unwrap());
            fs::create_dir(image.join("dep")).unwrap();
            for (name, _) in files.iter().chain(&[("m.cpp", "")]) {
                if !image.join(name).exists() {
                    fs::copy(src.join(name), image.join(name)).unwrap();
                }
            }
            trees.push(image);
        }
        let units = files.iter().map(|f| f.0).filter(|f| f.ends_with(".cpp") && *f != "m.cpp");
        let units: Vec<_> = units.chain(["m.cpp"]).collect();
        for tree in trees {
            for standard in STANDARDS {
                for of in 0..=gccs().count() {
                    let compiler = || match of {
                        0 => oracle::oracle().link(),
                        n => gccs().nth(n - 1).unwrap(),
                    };
                    let done = |mut c: std::process::Command| {
                        let out = c.output().unwrap();
                        let said = String::from_utf8_lossy(&out.stderr);
                        assert!(out.status.success(), "{c:?}: {said}\n{}", self.patch);
                    };
                    let mut link = compiler();
                    for unit in &units {
                        let object = self.root.join(unit).with_extension("o");
                        let mut c = compiler();
                        c.arg(format!("-std={standard}")).arg("-w");
                        c.args(flags.iter().filter(|f| f.0 == *unit).map(|f| f.1));
                        c.arg("-c").arg(tree.join(unit)).arg("-o").arg(&object);
                        done(c);
                        link.arg(object);
                    }
                    link.arg("-o").arg(self.root.join("prog"));
                    done(link);
                    let code = proc::program(self.root.join("prog")).status().unwrap().code();
                    assert_eq!(code, Some(value), "{standard}, {of}: {}", self.patch);
                }
            }
        }
    }
}

#[test]
fn written_probe() {
    let r = |head: &str, body: &str| format!("{REFLECT}{head}int r() {{ return {body}; }}\n");
    let own_a = "#include \"a.h\"\nint legacy::f() { return 3; }\n";
    let b = [("a.h", A_H), ("b.h", B_H), ("b.cpp", B)];
    let macro_a = format!("{own_a}#include \"common.h\"\nint a() {{ return CALL_F(); }}\n");
    let macro_r = r("#include \"common.h\"\n", "1");
    let group_h = "#pragma once\n#ifdef WITH_A\n#include \"a.h\"\n\
                   inline int via() { return legacy::f(); }\n#endif\n";
    let group_a = "#include \"h.h\"\nint legacy::f() { return 3; }\nint a() { return via(); }\n";
    let group_r = r("#include \"h.h\"\n", "1");
    let dep = "#pragma once\nnamespace legacy::sub { inline int d() { return 1; } }\n\
               namespace acme::sub { inline int e() { return 2; } }\n";
    let own = "#pragma once\nnamespace legacy::sub { inline int own() { return 3; } }\n";
    let dir_a = "#include \"s.h\"\nint a() { return legacy::sub::own(); }\n";
    let dir_r = r("#include \"dep/d.h\"\nusing namespace legacy::sub;\n", "d()");
    let programs: [(&str, Vec<(&str, &str)>, Files); 3] = [
        (
            "macro",
            [
                &b[..],
                &[("common.h", "#pragma once\n#define CALL_F() legacy::f()\n")],
                &[("a.cpp", &macro_a), ("r.cpp", &macro_r)],
            ]
            .concat(),
            &[],
        ),
        (
            "group",
            [&b[..], &[("h.h", group_h), ("a.cpp", group_a), ("r.cpp", &group_r)]].concat(),
            &[("a.cpp", "-DWITH_A")],
        ),
        (
            "directive",
            [&b[1..], &[("dep/d.h", dep), ("s.h", own), ("a.cpp", dir_a), ("r.cpp", &dir_r)]]
                .concat(),
            &[],
        ),
    ];
    for (name, files, flags) in &programs {
        let ran = run(name, "c++20", files, flags, 8);
        let c = ran.control();
        eprintln!("==== {name}: exit {} stop {} forward {:?}", ran.code, ran.stop(), c.get("forward_stop"));
        for key in ["judgments", "stays", "unpublished", "overruled", "holds"] {
            eprintln!("{key}: {:?}", c.get(key));
        }
        eprintln!("{}\n{}", ran.text, ran.patch);
        let _ = rows(c, "stays");
    }
}
