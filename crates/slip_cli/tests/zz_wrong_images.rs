//! Probe: programs whose value changes in the image that `migrate run`
//! publishes. Every test states the wanted end (refused, or equal values).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const CLANG: &str = "/usr/lib/llvm-19/bin/clang++";
const RANGE: &str = "#pragma once\nnamespace other { struct It { const int *p; }; struct Any { It i; constexpr Any(It x) : i(x) {} };\n\
    inline constexpr bool operator!=(It a, Any b) { return a.p + 1 != b.i.p; }\n\
    inline constexpr It &operator++(It &a) { ++a.p; return a; }\n\
    inline constexpr int operator*(It a) { return *a.p; }\n\
    struct R { int a[3] = {1, 2, 4}; constexpr It begin() const { return {a}; } constexpr It end() const { return {a + 3}; } }; }\n\
    namespace legacy { inline constexpr bool operator!=(other::It a, other::It b) { return a.p != b.p; }\n";

struct Case<'a> {
    files: &'a [(&'a str, &'a str)],
    units: &'a [&'a str],
    in_database: &'a [&'a str],
    options: &'a [&'a str],
}

fn value(dir: &Path, compiler: &str, std: &str, units: &[&str]) -> String {
    let out = dir.with_extension("exe");
    let o = Command::new(compiler)
        .args(["-w", &format!("-std={std}"), "-I", dir.to_str().unwrap(), "-o"])
        .arg(&out)
        .args(units.iter().map(|u| dir.join(u)))
        .output()
        .unwrap();
    if !o.status.success() {
        return "does not compile".into();
    }
    Command::new(&out).status().unwrap().code().unwrap().to_string()
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        if e.file_type().unwrap().is_dir() {
            copy(&e.path(), &to.join(e.file_name()));
        } else {
            fs::copy(e.path(), to.join(e.file_name())).unwrap();
        }
    }
}

/// Runs the engine; `None` when nothing is published, else the values of
/// clang++ and g++ before and after.
fn migrate(name: &str, std: &str, case: &Case) -> Option<([String; 2], [String; 2])> {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("zz-{name}-{std}"));
    if root.exists() {
        fs::remove_dir_all(&root).unwrap();
    }
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    for (f, text) in case.files {
        fs::write(src.join(f), text).unwrap();
    }
    let s = src.to_str().unwrap();
    let rows: Vec<String> = case
        .in_database
        .iter()
        .map(|u| {
            format!(
                "{{\"directory\":\"{s}\",\"file\":\"{s}/{u}\",\"arguments\":[\"{CLANG}\",\"-std={std}\",\"-I{s}\",\"-c\",\"{s}/{u}\"]}}"
            )
        })
        .collect();
    fs::write(src.join("compile_commands.json"), format!("[{}]", rows.join(","))).unwrap();
    fs::write(root.join("policy"), "").unwrap();
    let at = |f: &str| root.join(f).to_str().unwrap().to_owned();
    let o = Command::new(env!("CARGO_BIN_EXE_slip"))
        .env("SLIP_HARNESS", "1")
        .args(["migrate", "run", "-j", "1", "--from", "legacy", "--to", "acme"])
        .args(["--judged-control", "--judge-rounds", "40"])
        .args(case.options.iter().map(|x| x.replace("$SRC", s)))
        .args(["--policy", &at("policy"), "--db", &at("src/compile_commands.json")])
        .args(["--owned", s, "--readonly", &at("src/dep"), "--store", &at("store")])
        .args(["--summary", &at("summary.json"), "--patch", &at("final.patch")])
        .output()
        .unwrap();
    println!("{}", String::from_utf8_lossy(&o.stdout));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    if patch.is_empty() {
        return None;
    }
    let image = root.join("image");
    copy(&src, &image);
    let text = patch.replace(s, "a");
    fs::write(root.join("rel.patch"), text).unwrap();
    let p = Command::new("patch")
        .args(["-p1", "-d", image.to_str().unwrap(), "-i", &at("rel.patch")])
        .output()
        .unwrap();
    assert!(p.status.success(), "{}", String::from_utf8_lossy(&p.stdout));
    let both = |d: &Path| [value(d, CLANG, std, case.units), value(d, "g++-13", std, case.units)];
    Some((both(&src), both(&image)))
}

fn same(name: &str, std: &str, case: &Case) {
    if let Some((before, after)) = migrate(name, std, case) {
        assert_eq!(before, after, "{name} {std}: published, [clang++ 19, g++ 13]");
    }
}

/// `fn<5>(t)` parses as a call in C++17 only while lookup finds a template.
#[test]
fn zz_explicit_template_arguments_lose_the_template_name_in_cxx17() {
    let case = Case {
        files: &[
            ("dep/other.h", "#pragma once\nnamespace other { struct W {}; template <int N, class T> int fn(T) { return N; } }\n"),
            ("dep/pick.h", "#pragma once\nnamespace legacy { template <class T> int pick(T t) { return fn<5>(t); } }\n"),
            ("own.h", "#pragma once\n#include \"dep/other.h\"\nnamespace legacy { struct Z {}; template <int N> int fn(Z) { return 1; } }\n#include \"dep/pick.h\"\n"),
            ("m.cpp", "#include \"own.h\"\nnamespace legacy { int run() { return ::legacy::pick(other::W()); } }\nint main() { return legacy::run(); }\n"),
        ],
        units: &["m.cpp"],
        in_database: &["m.cpp"],
        options: &[],
    };
    same("template-name", "c++17", &case);
}

/// The instantiation is in an owned file that `--unobserved` names.
#[test]
fn zz_an_owned_unit_named_unobserved_changes_in_the_closed_world() {
    let case = Case {
        files: &[
            ("dep/os.h", "#pragma once\nnamespace legacy { struct os { int n = 0; }; inline os &operator<<(os &o, int v) { o.n += v; return o; } }\n"),
            ("dep/other.h", "#pragma once\nnamespace other { struct W { int w = 1; }; template <class O> O &operator<<(O &o, const W &) { o.n += 5; return o; } }\n"),
            ("dep/show.h", "#pragma once\n#include \"os.h\"\nnamespace legacy { template <class T> os &show(os &o, const T &t) { return o << t; } }\n"),
            ("own.h", "#pragma once\n#include \"dep/os.h\"\n#include \"dep/other.h\"\nnamespace legacy { inline os &operator<<(os &o, const other::W &) { o.n += 11; return o; } }\n#include \"dep/show.h\"\n"),
            ("m.cpp", "#include \"own.h\"\nint far();\nnamespace legacy { struct K { int k = 0; }; int run() { return far() + K().k; } }\nint main() { return legacy::run(); }\n"),
            ("w.cpp", "#include \"own.h\"\nint far() { legacy::os o; legacy::show(o, other::W()); return o.n; }\n"),
        ],
        units: &["m.cpp", "w.cpp"],
        in_database: &["m.cpp"],
        options: &["--unobserved", "$SRC/w.cpp"],
    };
    for std in ["c++17", "c++20", "c++23"] {
        same("unobserved", std, &case);
    }
}

fn range(name: &str, template: &str, call: &str, from: &[&str]) {
    let lib = format!("{RANGE}{template}\n}}\n");
    let main = format!("#include \"own.h\"\nnamespace legacy {{ int run() {{ return {call}; }} }}\nint main() {{ return legacy::run(); }}\n");
    let files = [
        ("dep/lib.h", lib.as_str()),
        ("own.h", "#pragma once\n#include \"dep/lib.h\"\n"),
        ("m.cpp", main.as_str()),
    ];
    let case = Case { files: &files, units: &["m.cpp"], in_database: &["m.cpp"], options: &[] };
    for std in from {
        same(name, std, &case);
    }
}

/// clang++ looks a range-for's operators up again from the function that
/// makes it instantiate the body, and that function moves.
#[test]
fn zz_a_range_for_in_a_constexpr_function_changes_with_its_caller() {
    range(
        "range-constexpr",
        "template <class T> constexpr int go() { T r{}; int s = 0; for (int v : r) s += v; return s; }",
        "::legacy::go<other::R>()",
        &["c++17", "c++20", "c++23"],
    );
}

#[test]
fn zz_a_range_for_in_a_default_argument_changes_with_its_caller() {
    range(
        "range-default-argument",
        "template <class T> int pick(const T &, int n = [](const auto &r) { int s = 0; for (int v : r) s += v; return s; }(T())) { return n; }",
        "::legacy::pick(other::R())",
        &["c++17", "c++20", "c++23"],
    );
}
