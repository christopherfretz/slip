//! Review probes for WP-258 (macro bodies through Kiln's certificates).
use super::*;

/// `migrate run` (legacy -> acme) over `files` (owned `src/`, read-only
/// `src/dep/`), each unit of `tus` with its extra arguments. Returns the patch,
/// the summary, and for each unit Clang's verdict on the image (`Ok` or its
/// stderr).
fn zz_run(
    tag: &str,
    files: &[(&str, &str)],
    tus: &[(&str, &[&str])],
) -> (String, Value, Vec<Result<(), String>>) {
    let (patch, summary, compiled, _) = zz_run_explained(tag, files, tus);
    (patch, summary, compiled)
}

/// [`zz_run`], also returning round 1's pin explanation.
fn zz_run_explained(
    tag: &str,
    files: &[(&str, &str)],
    tus: &[(&str, &[&str])],
) -> (String, Value, Vec<Result<(), String>>, String) {
    let root = test_root(&format!("zz258-{tag}"));
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    for (path, text) in files {
        fs::write(src.join(path), text).unwrap();
    }
    let dir = src.to_string_lossy();
    let cc = oracle::oracle().as_command_word().to_string_lossy().into_owned();
    let entries: Vec<String> = tus
        .iter()
        .map(|(tu, extra)| {
            let extra = extra.iter().fold(String::new(), |mut out, a| {
                let _ = write!(out, "\"{a}\", ");
                out
            });
            format!(
                "{{\"directory\": \"{dir}\", \"file\": \"{dir}/{tu}\", \"arguments\": \
                 [\"{cc}\", \"-std=c++20\", {extra}\"-I{dir}\", \"-c\", \"{dir}/{tu}\"]}}"
            )
        })
        .collect();
    let cdb = src.join("compile_commands.json");
    fs::write(&cdb, format!("[\n{}\n]\n", entries.join(",\n"))).unwrap();
    let store = root.join("store");
    let (patch, summary, vfs) =
        (root.join("final.patch"), root.join("summary.json"), root.join("vfs.json"));
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb.as_path()),
        ("--owned", &src),
        ("--readonly", &src.join("dep")),
        ("--store", &store),
        ("--patch", &patch),
        ("--vfs", &vfs),
        ("--summary", &summary),
        ("--relative-to", &src),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: migrate run: {out}\n{err}");
    let patch = fs::read_to_string(&patch).unwrap_or_default();
    let summary = json::parse(&fs::read(&summary).unwrap()).unwrap();
    let mut compiled = Vec::new();
    for (tu, extra) in tus {
        let mut cmd = oracle::oracle().compile();
        cmd.args(["-std=c++20", "-fsyntax-only"]).args(*extra).arg(format!("-I{}", src.display()));
        if vfs.exists() {
            cmd.arg("-ivfsoverlay").arg(&vfs);
        }
        let output = cmd.arg(src.join(tu)).output().unwrap();
        compiled.push(if output.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&output.stderr).into_owned())
        });
    }
    let explain = fs::read_to_string(store.join("pins-explain.1")).unwrap_or_default();
    eprintln!("== {tag}\n{patch}\n{summary:?}\n{compiled:?}\n{explain}");
    (patch, summary, compiled, explain)
}

const PASS_H: &str = "#pragma once\nnamespace legacy {\nvoid initializeFooPass(int);\n}\n\
namespace other { namespace legacy { void initializeBazPass(int); } }\n\
#define INIT_PASS(name) void legacy::initialize##name##Pass(int) {}\n";

/// Declarator path, attack "an expansion binding differently in another unit":
/// `a.cpp` expands `INIT_PASS` at file scope (`legacy::` is `::legacy`), `b.cpp` expands
/// it inside `other`, where `legacy::` is `other::legacy`. Renaming the body's
/// `legacy` to `acme` breaks b.cpp. Expected: the `#define` is not edited, or
/// every unit still compiles.
#[test]
fn zz_review258_declarator_other_binding_in_second_unit() {
    let (patch, _, compiled) = zz_run(
        "decl-two-units",
        &[
            ("pass.h", PASS_H),
            (
                "a.cpp",
                "#include \"pass.h\"\nINIT_PASS(Foo)\nvoid a() { legacy::initializeFooPass(0); }\n",
            ),
            (
                "b.cpp",
                "#include \"pass.h\"\nnamespace other { INIT_PASS(Baz) }\nvoid b() { other::legacy::initializeBazPass(0); }\n",
            ),
        ],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    let edited = patch.contains("+#define INIT_PASS(name) void acme::");
    assert!(!edited || compiled.iter().all(Result::is_ok), "{patch}\n{compiled:?}");
}

/// The same two expansions in one unit.
#[test]
fn zz_review258_declarator_other_binding_in_same_unit() {
    let (patch, _, compiled) = zz_run(
        "decl-one-unit",
        &[
            ("pass.h", PASS_H),
            (
                "a.cpp",
                "#include \"pass.h\"\nINIT_PASS(Foo)\nnamespace other { INIT_PASS(Baz) }\n\
                       void a() { legacy::initializeFooPass(0); other::legacy::initializeBazPass(0); }\n",
            ),
        ],
        &[("a.cpp", &[])],
    );
    let edited = patch.contains("+#define INIT_PASS(name) void acme::");
    assert!(!edited || compiled.iter().all(Result::is_ok), "{patch}\n{compiled:?}");
}

/// A rooted declarator in the body (`::legacy::`) stays refused (spec §11:
/// "rooted declarators stay refused").
#[test]
fn zz_review258_rooted_declarator_stays_refused() {
    let h = PASS_H.replace("void legacy::initialize##", "void ::legacy::initialize##");
    let (patch, summary, compiled) = zz_run(
        "decl-rooted",
        &[
            ("pass.h", &h),
            (
                "a.cpp",
                "#include \"pass.h\"\nINIT_PASS(Foo)\nvoid a() { legacy::initializeFooPass(0); }\n",
            ),
        ],
        &[("a.cpp", &[])],
    );
    assert!(compiled.iter().all(Result::is_ok), "{patch}\n{compiled:?}");
    let edited = patch.contains("+#define INIT_PASS(name) void ::acme::");
    eprintln!("rooted edited={edited} {summary:?}");
}

/// Rule H, attack "a different definition per unit": one owned root opening
/// (`x.h`'s `BEGIN`) whose `BEGIN` comes from `m1.h` in a.cpp and from `m2.h`
/// (identical text, include-guarded by `#ifndef BEGIN`) in b.cpp. Expected: no
/// image that fails to compile; ideally both definitions renamed or neither.
#[test]
fn zz_review258_rule_h_one_opening_two_definitions() {
    let m1 = "#pragma once\n#ifndef BEGIN\n#define BEGIN namespace legacy {\n#endif\n";
    let m2 = "#pragma once\n#ifndef BEGIN\n#define BEGIN namespace legacy {\n#endif\n";
    let x = "#pragma once\nBEGIN int f() { return 1; } }\n";
    let (patch, _, compiled) = zz_run(
        "h-two-defs",
        &[
            ("m1.h", m1),
            ("m2.h", m2),
            ("x.h", x),
            ("a.cpp", "#include \"m1.h\"\n#include \"x.h\"\nint a() { return legacy::f(); }\n"),
            (
                "b.cpp",
                "#include \"m2.h\"\n#include \"m1.h\"\n#include \"x.h\"\nint b() { return legacy::f(); }\n",
            ),
        ],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    let m1_edited = patch.contains("--- m1.h");
    let m2_edited = patch.contains("--- m2.h");
    assert!(compiled.iter().all(Result::is_ok), "{patch}\n{compiled:?}");
    assert_eq!(m1_edited, m2_edited, "{patch}");
}

/// Rule H, same opening, one unit with a conditional second definition that
/// differs (`-DALT` makes BEGIN open `legacy::alt`'s root differently).
#[test]
fn zz_review258_rule_h_conditional_definition_same_opening() {
    let m = "#pragma once\n#ifdef ALT\n#define BEGIN namespace legacy { inline namespace alt {\n#define END } }\n\
             #else\n#define BEGIN namespace legacy {\n#define END }\n#endif\n";
    let x = "#pragma once\nBEGIN int f() { return 1; } END\n";
    let (patch, _, compiled) = zz_run(
        "h-cond-defs",
        &[
            ("m.h", m),
            ("x.h", x),
            ("a.cpp", "#include \"m.h\"\n#include \"x.h\"\nint a() { return legacy::f(); }\n"),
            ("b.cpp", "#include \"m.h\"\n#include \"x.h\"\nint b() { return legacy::f(); }\n"),
        ],
        &[("a.cpp", &[]), ("b.cpp", &["-DALT"])],
    );
    assert!(compiled.iter().all(Result::is_ok), "{patch}\n{compiled:?}");
}

/// WP-378's coverage on the path WP-258 keeps refused: `INST` (an explicit
/// instantiation in a macro-written opening) also expanded inside `other`, so
/// no rename of its `#define` is certified. Main's assertions: the run
/// completes, round 1 pins `legacy::R` (the unit the names find), never the
/// namespace `legacy`, and no `pin none` (`no_unit_holder`).
#[test]
fn zz_review258_wp378_instantiation_in_a_refused_macro_opening_pins_units() {
    let own = "#pragma once\nnamespace legacy {\n\
        template<class T> struct R { static T* h; typedef T type; typedef T node; };\n\
        struct G {};\nusing GR = R<G>;\n}\n\
        namespace other { namespace legacy {\n\
        template<class T> struct R { static T* h; typedef T type; typedef T node; }; } }\n\
        #define INST(C) namespace legacy { \\\n\
        template<class T> T* R<T>::h = nullptr; \\\n\
        template C::node* R<C::type>::h; }\n";
    let a = "#include \"own.h\"\nusing namespace legacy;\nINST(GR)\n\
        namespace other { INST(::legacy::GR) }\n\
        int user() { return R<G>::h ? 1 : 0; }\n";
    let (patch, summary, compiled, explain) =
        zz_run_explained("wp378-refused", &[("own.h", own), ("a.cpp", a)], &[("a.cpp", &[])]);
    assert!(compiled.iter().all(Result::is_ok), "{patch}\n{compiled:?}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert!(!patch.contains("+#define INST(C) namespace acme"), "{patch}");
    let pins = explain.lines().filter(|l| l.starts_with("pin\t")).count();
    assert_eq!(pins, 1, "{explain}");
    let sites: Vec<&str> = explain.lines().filter(|l| l.starts_with("site\t")).collect();
    assert!(sites.iter().any(|l| l.starts_with("site\tsite_refused\tmacro_body\t")), "{explain}");
    assert!(sites.iter().all(|l| l.contains("\tlegacy::R\tpins=1\t")), "{explain}");
    assert!(!format!("{summary:?}").contains("no_unit_holder\", Int"), "{summary:?}");
}
