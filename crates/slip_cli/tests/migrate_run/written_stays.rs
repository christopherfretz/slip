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
    let (code, text, summary) = run_to_end(&root, "", main, "", &extra, (&all, standard), |db| {
        let raw = fs::read_to_string(db).unwrap();
        let lines = raw.lines().map(|line| {
            let mut line = line.to_owned();
            let of = |unit: &str| line.contains(&format!("/{unit}\""));
            let given = flags.iter().filter(|f| of(f.0));
            let mut with: String = given.flat_map(|f| ["\"", f.1, "\", "]).collect();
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
        let units = files.iter().map(|f| f.0).filter(|f| f.contains(".cpp") && *f != "m.cpp");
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

/// The unit names and reasons, the readers with the reason of each, and the
/// sites (`file:line write`, reader) of one stay.
type Stay = (Vec<(String, String)>, Vec<(String, String)>, Vec<(String, String)>);

impl Ran {
    /// The path below the source tree.
    fn below<'a>(&self, path: &'a str) -> &'a str {
        path.strip_prefix(&format!("{}/", self.root.join("src").display())).unwrap_or(path)
    }

    fn stays(&self) -> Vec<Stay> {
        let of = |stay: &Value, list, first, second| {
            let both = |row: &Value| {
                let text = |key| self.below(get_str(row, key).unwrap()).to_owned();
                (text(first), text(second))
            };
            let mut all: Vec<_> = rows(stay, list).iter().map(both).collect();
            all.sort_unstable();
            all
        };
        let one = |stay: &Value| {
            let sites = stay.get("sites").map(|_| rows(stay, "sites")).unwrap_or_default();
            let site = |row: &Value| {
                let line = get_u64(row, "line").unwrap();
                let text = |key| self.below(get_str(row, key).unwrap());
                (format!("{}:{line} {}", text("file"), text("write")), text("main").to_owned())
            };
            let sites = sites.iter().map(site).collect();
            (of(stay, "units", "name", "reason"), of(stay, "files", "main", "reason"), sites)
        };
        rows(self.control(), "stays").iter().map(one).collect()
    }

    fn says(&self, line: &str) -> bool {
        let src = format!("{}/", self.root.join("src").display());
        self.text.replace(&src, "").lines().any(|l| l == line)
    }

    /// `legacy::g` moved in its three files and no other file has an edit.
    /// `r.cpp`, whose compiler does not take its command, was released by an
    /// option, so the exit code says that it is not confirmed.
    fn only_g_moved(&self) {
        assert_eq!((self.code, self.stop()), (5, "refusal_free"), "{}", self.text);
        let changed: Vec<_> =
            self.patch.lines().filter_map(|line| line.strip_prefix("+++ ")).collect();
        assert_eq!(changed, ["b.cpp", "b.h", "m.cpp"], "{}", self.patch);
        assert!(self.says("unchanged, not decided r.cpp rows=1"), "{}", self.text);
    }
}

fn pair(a: &str, b: &str) -> (String, String) {
    (a.to_owned(), b.to_owned())
}

fn reader(head: &str, body: &str) -> String {
    format!("{REFLECT}{head}int r() {{ return {body}; }}\n")
}

const WHY: &str = "unsupported Reflectee/Null; source: does not compile: clang++-19: error: \
                   unknown argument: '-freflection'";

/// `legacy::f` alone is held for `r.cpp`, and `legacy::g` moves.
fn holds_f(tag: &str, files: Files, flags: Files) {
    let all = [&[("a.h", A_H), ("b.h", B_H), ("b.cpp", B)], files].concat();
    for standard in STANDARDS {
        let ran = run(tag, standard, &all, flags, 8);
        let held = (vec![pair("legacy::f()", "written")], vec![pair("r.cpp", "written")], vec![]);
        assert_eq!(ran.stays(), [held], "{standard}");
        let line = format!(
            "stays all that is written for in what r.cpp reads: 1 mover(s) held back, {WHY}"
        );
        assert!(ran.says(&line), "{standard}: {}", ran.text);
        ran.only_g_moved();
    }
}

const DEFINES_F: &str = "#include \"a.h\"\nint legacy::f() { return 3; }\n";

/// Only `a.cpp` expands the macro, so `r.cpp` reads no declaration of what its
/// body names.
#[test]
fn written_a_macro_body_that_names_a_mover_holds_that_mover() {
    let _back_out = back_out::back_out();
    let common = "#pragma once\n#define CALL_F() legacy::f()\n";
    let a = format!("{DEFINES_F}#include \"common.h\"\nint a() {{ return CALL_F(); }}\n");
    let r = reader("#include \"common.h\"\n", "1");
    holds_f("macro", &[("common.h", common), ("a.cpp", &a), ("r.cpp", &r)], &[]);
}

#[test]
fn written_text_of_a_group_only_another_reader_enters_holds_its_mover() {
    let _back_out = back_out::back_out();
    let h = "#pragma once\n#ifdef WITH_A\n#include \"a.h\"
inline int via() { return legacy::f(); }\n#endif\n";
    let a = "#include \"h.h\"\nint legacy::f() { return 3; }\nint a() { return via(); }\n";
    let r = reader("#include \"h.h\"\n", "1");
    holds_f("group", &[("h.h", h), ("a.cpp", a), ("r.cpp", &r)], &[("a.cpp", "-DWITH_A")]);
}

const DEP: &str = "#pragma once\nnamespace legacy::sub { inline int d() { return 1; } }\n\
                   namespace acme::sub { inline int e() { return 2; } }\n";

/// The directive in `r.cpp` is written because `own` moves, so `own` is its
/// subject, though `r.cpp` does not read `s.h`. The mover goes first: it stays,
/// the directive is then right as it is, and no write is taken back.
#[test]
fn written_a_directive_rewritten_for_other_readers_is_kept_as_written() {
    let _back_out = back_out::back_out();
    let own = "#pragma once\nnamespace legacy::sub { inline int own() { return 3; } }\n";
    let a = "#include \"s.h\"\nint a() { return legacy::sub::own(); }\n";
    let r = reader("#include \"dep/d.h\"\nusing namespace legacy::sub;\n", "d()");
    let files =
        [("b.h", B_H), ("b.cpp", B), ("dep/d.h", DEP), ("s.h", own), ("a.cpp", a), ("r.cpp", &r)];
    for standard in STANDARDS {
        let ran = run("directive", standard, &files, &[], 8);
        let units = vec![pair("legacy::sub::own()", "written")];
        assert_eq!(ran.stays(), [(units, vec![pair("r.cpp", "written")], vec![])], "{standard}");
        ran.only_g_moved();
    }
}

/// Writes that are for no mover: an opening without a declaration, and one with
/// an assertion alone. Each stays as written, and the rest is published.
#[test]
fn written_text_that_is_for_no_mover_is_kept_as_written() {
    let _back_out = back_out::back_out();
    let r = reader("#include \"common.h\"\n", "1");
    let a = format!("{DEFINES_F}#include \"common.h\"\nint a() {{ return legacy::f(); }}\n");
    let assertion = "#pragma once\nnamespace legacy { static_assert(sizeof(int) == 4); }\n";
    for standard in STANDARDS {
        for (name, common) in
            [("empty", "#pragma once\nnamespace legacy {}\n"), ("assertion", assertion)]
        {
            let files = [
                ("a.h", A_H),
                ("b.h", B_H),
                ("b.cpp", B),
                ("common.h", common),
                ("a.cpp", &a),
                ("r.cpp", &r),
            ];
            let ran = run(name, standard, &files, &[], 8);
            let site = pair("common.h:2 acme", "r.cpp");
            assert_eq!(ran.stays(), [(vec![], vec![], vec![site])], "{name} {standard}");
            assert!(ran.says("kept as written common.h:2: for r.cpp"), "{}", ran.text);
            assert_eq!((ran.code, ran.stop()), (5, "refusal_free"), "{}", ran.text);
            // Both functions move, and the header has no edit.
            assert!(ran.patch.contains("+namespace acme { int f(); }"), "{}", ran.patch);
            assert!(ran.patch.contains("+namespace acme { int g(); }"), "{}", ran.patch);
            assert!(!ran.patch.contains("+++ common.h"), "{}", ran.patch);
        }
    }
}

/// The `asm` has a `_Z`, so its text could name what moves (WP-921), and
/// `r.cpp` is judged though no edit reaches it. Nothing that it reads can stay, and nothing is written there.
/// A text that can name nothing of the kind does not count (WP-921): the reader is
/// unchanged, and all is published.
#[test]
fn written_a_reader_no_edit_reaches_ends_the_run_and_says_so() {
    let _back_out = back_out::back_out();
    let a = format!("{DEFINES_F}int a() {{ return legacy::f(); }}\n");
    let asm = |symbol: &str| reader(&format!("asm(\".globl {symbol}\");\n"), "1");
    let [r, other] = [asm("_Zunused"), asm("unused_label")];
    let files = |r| [("a.h", A_H), ("b.h", B_H), ("b.cpp", B), ("a.cpp", &*a), ("r.cpp", r)];
    for standard in STANDARDS {
        let ran = run("unreached-other", standard, &files(&other), &[], 8);
        assert_eq!((ran.code, ran.stop()), (5, "refusal_free"), "{}", ran.text);
        assert!(ran.stays().is_empty(), "{}", ran.text);
        for name in ["f", "g"] {
            let moved = format!("+namespace acme {{ int {name}(); }}");
            assert!(ran.patch.contains(&moved), "{}", ran.patch);
        }
        let ran = run("unreached", standard, &files(&r), &[], 8);
        assert_eq!((ran.code, ran.stop()), (0, "rejected"), "{}", ran.text);
        assert_eq!(get_str(ran.control(), "forward_stop"), Some("nothing_to_propose"));
        assert!((ran.patch.is_empty(), ran.stays().is_empty()) == (true, true), "{}", ran.patch);
        let line = "nothing is left to keep back for r.cpp: no edit reaches it";
        assert!(ran.says(line), "{standard}: {}", ran.text);
    }
}

/// Two refused readers of one edited header, then one that has a mover of its
/// own, which stays first, then a mover whose stay leaves a scope that moved
/// without it: `a.cpp` is refused, and the stays after it cure that.
#[test]
fn written_is_one_of_several_stays() {
    let _back_out = back_out::back_out();
    let common = "#pragma once\n#define CALL_F() legacy::f()\n";
    let a = format!("{DEFINES_F}#include \"common.h\"\nint a() {{ return CALL_F(); }}\n");
    let r = reader("#include \"common.h\"\n", "1");
    let other = r.replace("int r()", "int other()");
    let mine = reader(
        "#include \"common.h\"\nnamespace legacy { static int mine() { return 1; } }\n",
        "legacy::mine()",
    );
    let base = [("a.h", A_H), ("b.h", B_H), ("b.cpp", B), ("common.h", common), ("a.cpp", &a)];
    let written = |mover: &str, readers: &[&str]| -> Stay {
        let readers = readers.iter().map(|r| pair(r, "written")).collect();
        (vec![pair(mover, "written")], readers, vec![])
    };
    let two =
        run("two", "c++20", &[&base[..], &[("r.cpp", &r), ("r2.cpp", &other)]].concat(), &[], 8);
    assert_eq!(two.stays(), [written("legacy::f()", &["r.cpp", "r2.cpp"])]);
    two.only_g_moved();
    let own = run("own", "c++20", &[&base[..], &[("r.cpp", &mine)]].concat(), &[], 8);
    let first = pair("legacy::mine()", "unverifiable");
    let first = (vec![first], vec![pair("r.cpp", "unverifiable")], vec![]);
    assert_eq!(own.stays(), [first, written("legacy::f()", &["r.cpp"])]);
    own.only_g_moved();
    let t = "#pragma once\nnamespace legacy { struct T { int v; };
inline int k(T t) { return t.v; }\nint f(T); }\n";
    let a = "#include \"t.h\"\n#include \"common.h\"\nint legacy::f(T t) { return k(t); }
namespace legacy { int h(T t) { return f(t) - t.v; } }
int a() { return CALL_F(legacy::T{3}) + legacy::h({2}) + f(legacy::T{0}); }\n";
    let common = common.replace("CALL_F() legacy::f()", "CALL_F(X) legacy::f(X)");
    let files = [
        ("t.h", t),
        ("b.h", B_H),
        ("b.cpp", B),
        ("common.h", &common),
        ("a.cpp", a),
        ("r.cpp", &r),
    ];
    let cured = run("cured", "c++20", &files, &[], 8);
    let stays = cured.stays();
    assert_eq!(stays[0], written("legacy::f(legacy::T)", &["r.cpp"]));
    let names: Vec<_> = stays.iter().flat_map(|stay| &stay.0).map(|unit| &*unit.0).collect();
    let all = ["legacy::f(legacy::T)", "legacy::h(legacy::T)", "legacy::T", "legacy::k(legacy::T)"];
    assert_eq!(names, all, "{stays:?}");
    cured.only_g_moved();
}
