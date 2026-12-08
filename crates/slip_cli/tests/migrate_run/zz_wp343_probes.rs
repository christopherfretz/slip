//! Review probes for WP-343 (zz: not permanent). Each fixture is run with
//! `migrate run`, every TU's image is compiled with real `clang++`, and the
//! edited observers are verified. `static_assert`s on return types make a lookup
//! that resolves differently in the image a Clang rejection.
use super::*;

/// `wp343_run` without its asserts: (patch, per-TU clang result, verify verdict).
fn zz_run(tag: &str, files: &[(&str, &str)], tus: &[&str]) -> (String, Vec<String>, String) {
    let root = test_root(&format!("zz-wp343-{tag}"));
    let src = root.join("src");
    let dep = src.join("dep");
    fs::create_dir_all(&dep).unwrap();
    for (path, text) in files {
        fs::write(src.join(path), text).unwrap();
    }
    let clangxx = oracle::oracle();
    let cdb = write_cdb(&src, clangxx.as_command_word(), tus);
    let migrate_store = root.join("migrate-store");
    let verify_store = root.join("verify-store");
    let (patch, vfs, decl, summary, report) = (
        root.join("final.patch"),
        root.join("vfs.json"),
        root.join("declared.decl"),
        root.join("summary.json"),
        root.join("verify-report.json"),
    );
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb.as_path()),
        ("--owned", &src),
        ("--readonly", &dep),
        ("--store", &migrate_store),
        ("--patch", &patch),
        ("--vfs", &vfs),
        ("--declared", &decl),
        ("--summary", &summary),
        ("--relative-to", &src),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: migrate run: {out}\n{err}");
    let patch_text = fs::read_to_string(&patch).unwrap_or_default();
    let mut clang = Vec::new();
    for tu in tus {
        let output = clangxx
            .compile()
            .args(["-std=c++20", "-fsyntax-only"])
            .arg(format!("-I{}", src.display()))
            .arg("-ivfsoverlay")
            .arg(&vfs)
            .arg(src.join(tu))
            .output()
            .unwrap();
        clang.push(if output.status.success() {
            format!("{tu}: ok")
        } else {
            format!("{tu}: REJECTED {}", String::from_utf8_lossy(&output.stderr))
        });
    }
    let mut args = os(&["parse", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb.as_path()),
        ("--store", &verify_store),
        ("--owned", &src),
        ("--readonly", &dep),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, None);
    assert_eq!(code, 0, "{tag}: parse: {out}\n{err}");
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim().to_owned();
    let summary = json::parse(&fs::read(&summary).unwrap()).unwrap();
    let Some(ov) = get_str(&summary, "overlay") else {
        let v = "no overlay".to_owned();
        println!("== {tag}\n{patch_text}\n{clang:?}\nverify: {v}");
        return (patch_text, clang, v);
    };
    let ov_id = Digest::from_hex(ov).unwrap();
    {
        let mstore = Store::open(&migrate_store, Access::Shared).unwrap();
        let ov_bytes = mstore.read_object(Object::Overlay, &ov_id).unwrap().unwrap();
        let ov = Overlay::from_bytes(&ov_bytes).unwrap();
        let vstore = Store::open(&verify_store, Access::Exclusive).unwrap();
        for f in &ov.files {
            if f.post.content != f.pre.content {
                vstore.publish_blob(&mstore.read_blob(&f.post.content).unwrap().unwrap()).unwrap();
            }
        }
        vstore.publish_object(Object::Overlay, &ov_bytes).unwrap();
    }
    let Some(Value::Array(units)) = get_field(&summary, "units") else { panic!("{tag}: units") };
    let ids: Vec<_> = units
        .iter()
        .filter(|unit| get_field(unit, "edited") == Some(&Value::Bool(true)))
        .map(|unit| get_str(unit, "observer").unwrap())
        .collect();
    if ids.is_empty() {
        let v = "no edited unit".to_owned();
        println!("== {tag}\n{patch_text}\n{clang:?}\nverify: {v}");
        return (patch_text, clang, v);
    }
    let selection = root.join("verify-observers");
    fs::write(&selection, ids.join("\n")).unwrap();
    let mut args = os(&["verify", "--round", "1", "--findings", "1000", "-j", "1"]);
    args.extend(["--plan".into(), plan.into(), "--overlay".into(), ov_id.to_string().into()]);
    for (flag, path) in [
        ("--store", verify_store.as_path()),
        ("--declared", &decl),
        ("--harness-selection", &selection),
        ("--report", &report),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert!(matches!(code, 0 | 1), "{tag}: verify: {out}\n{err}");
    let rep = json::parse(&fs::read(&report).unwrap()).unwrap();
    let v =
        format!("{} {:?}", get_str(&rep, "verdict").unwrap_or("?"), get_field(&rep, "findings"));
    println!("== {tag}\n{patch_text}\n{clang:?}\nverify: {v}");
    (patch_text, clang, v)
}

fn all_ok(clang: &[String]) -> bool {
    clang.iter().all(|c| c.ends_with(": ok"))
}

const NINE: &str =
    "int d1(); int d2(); int d3(); int d4(); int d5(); int d6(); int d7(); int d8();\n";

/// WP-343 new `pair` arm: a TU directive that reaches only stayers while a mover
/// overload is declared before it. Overload resolution through the pair is unchanged.
#[test]
fn zz_pair_overloads_reaching_only_a_stayer() {
    let (patch, clang, v) = zz_run(
        "pair-overloads",
        &[
            ("dep/keep.h", "#pragma once\nnamespace legacy { long f(long); int dep_anchor(); }\n"),
            ("own.h", "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy { char f(int); }\n"),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\n\
                 namespace legacy { char f(int) { return 1; } }\n\
                 int user() { static_assert(sizeof(f(1L)) == sizeof(long)); return f(2L) + dep_anchor(); }\n\
                 int user2() { static_assert(sizeof(f(1)) == 1); return f(3); }\n",
            ),
        ],
        &["a.cpp"],
    );
    assert!(all_ok(&clang), "{clang:?}\n{patch}");
    assert!(v.starts_with("verified"), "{v}\n{patch}");
}

/// WP-343 `pair_guarded` with overloads split across the parts, and a use between
/// the directive and the mover's declaration.
#[test]
fn zz_guarded_overloads_and_early_use() {
    let keep =
        format!("#pragma once\nnamespace legacy {{\n{NINE}long f(long); int dep_anchor();\n}}\n");
    let (patch, clang, v) = zz_run(
        "guarded-overloads",
        &[
            ("dep/keep.h", &keep),
            ("own.h", "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy { char f(int); }\n"),
            (
                "a.cpp",
                "#include \"dep/keep.h\"\nusing namespace legacy;\n\
                 int early() { static_assert(sizeof(f(1)) == sizeof(long)); return f(1) + dep_anchor(); }\n\
                 #include \"own.h\"\n\
                 namespace legacy { char f(int) { return 1; } }\n\
                 int late() { static_assert(sizeof(f(1)) == 1); return f(1) + f(2L); }\n",
            ),
        ],
        &["a.cpp"],
    );
    assert!(all_ok(&clang), "{clang:?}\n{patch}");
    assert!(v.starts_with("verified"), "{v}\n{patch}");
}

/// WP-343 guard inside a linkage specification at TU scope.
#[test]
fn zz_guarded_in_extern_cxx() {
    let keep = format!("#pragma once\nnamespace legacy {{\n{NINE}int dep_anchor();\n}}\n");
    let (patch, clang, v) = zz_run(
        "guarded-extern",
        &[
            ("dep/keep.h", &keep),
            (
                "own.h",
                "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy { int owned_fn(); }\n",
            ),
            (
                "a.cpp",
                "#include \"own.h\"\nextern \"C++\" {\nusing namespace legacy;\n}\n\
                 namespace legacy { int owned_fn() { return 1; } }\n\
                 int user() { return owned_fn() + dep_anchor(); }\n",
            ),
        ],
        &["a.cpp"],
    );
    assert!(all_ok(&clang), "{clang:?}\n{patch}");
    assert!(v.starts_with("verified"), "{v}\n{patch}");
}

/// WP-343 `guardable`: a nominee whose path holds an inline namespace gets no guard
/// (an empty first opening would make the later `inline` opening ill-formed). On this
/// head the inline opening is refused earlier (`inline_view`), so no guard is reached.
#[test]
fn zz_no_guard_through_an_inline_namespace() {
    let keep = format!(
        "#pragma once\nnamespace legacy {{ inline namespace v {{\n{NINE}int dep_anchor();\n}} }}\n"
    );
    let (patch, clang, _v) = zz_run(
        "guard-inline",
        &[
            ("dep/keep.h", &keep),
            (
                "own.h",
                "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy { inline namespace v { int owned_fn(); } }\n",
            ),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy::v;\n\
                 namespace legacy { inline namespace v { int owned_fn() { return 1; } } }\n\
                 int user() { return owned_fn() + dep_anchor(); }\n",
            ),
        ],
        &["a.cpp"],
    );
    assert!(all_ok(&clang), "{clang:?}\n{patch}");
    assert!(!patch.contains("namespace acme { namespace v { } }"), "{patch}");
}

/// WP-343 block-directive respelling: a block directive in a moved member whose
/// target names a namespace that stays under the root while a namespace of the
/// same name exists at global scope. As written, from `acme::W::f`, `detail` would
/// find `::detail`: a different nominee, and `h(1)` a different overload.
#[test]
fn zz_block_target_captured_by_a_global_namespace() {
    let (patch, clang, v) = zz_run(
        "block-global-capture",
        &[
            (
                "dep/keep.h",
                "#pragma once\nnamespace detail { long h(long); }\n\
                 namespace legacy { int dep_anchor(); namespace detail { char h(int); } }\n",
            ),
            (
                "own.h",
                "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy { struct W { static int f(); }; }\n",
            ),
            (
                "a.cpp",
                "#include \"own.h\"\nint legacy::W::f() {\n  using namespace detail;\n\
                 static_assert(sizeof(h(1)) == 1);\n  return h(1);\n}\n",
            ),
        ],
        &["a.cpp"],
    );
    assert!(all_ok(&clang), "{clang:?}\n{patch}");
    assert!(v.starts_with("verified"), "{v}\n{patch}");
}

/// Same capture with a qualified target whose first component stays.
#[test]
fn zz_block_qualified_target_captured_by_a_global_namespace() {
    let (patch, clang, v) = zz_run(
        "block-global-capture-q",
        &[
            (
                "dep/keep.h",
                "#pragma once\nnamespace detail { namespace x { long h(long); } }\n\
                 namespace legacy { int dep_anchor(); namespace detail { namespace x { char h(int); } } }\n",
            ),
            (
                "own.h",
                "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy { struct W { static int f(); }; }\n",
            ),
            (
                "a.cpp",
                "#include \"own.h\"\nint legacy::W::f() {\n  using namespace detail::x;\n\
                 static_assert(sizeof(h(1)) == 1);\n  return h(1);\n}\n",
            ),
        ],
        &["a.cpp"],
    );
    assert!(all_ok(&clang), "{clang:?}\n{patch}");
    assert!(v.starts_with("verified"), "{v}\n{patch}");
}

/// A block directive in a moved member whose nominee is split (a part on each side):
/// overloads split across the parts keep their resolution.
#[test]
fn zz_block_directive_split_nominee_overloads() {
    let (patch, clang, v) = zz_run(
        "block-split-nominee",
        &[
            (
                "dep/keep.h",
                "#pragma once\nnamespace legacy { int dep_anchor(); namespace sys { long g(long); } }\n",
            ),
            (
                "own.h",
                "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\n\
                 namespace sys { char g(int); }\nstruct W { static int f(); };\n}\n",
            ),
            (
                "a.cpp",
                "#include \"own.h\"\nnamespace legacy { namespace sys { char g(int) { return 1; } } }\n\
                 int legacy::W::f() {\n  using namespace sys;\n\
                 static_assert(sizeof(g(1L)) == sizeof(long));\n  static_assert(sizeof(g(1)) == 1);\n\
                 return g(1L) + g(1);\n}\n",
            ),
        ],
        &["a.cpp"],
    );
    assert!(all_ok(&clang), "{clang:?}\n{patch}");
    assert!(v.starts_with("verified"), "{v}\n{patch}");
}

/// A block directive in a function that stays, whose nominee moves entirely.
#[test]
fn zz_block_directive_in_a_staying_function_nominee_moves() {
    let (patch, clang, v) = zz_run(
        "block-stays-nominee-moves",
        &[
            (
                "dep/keep.h",
                "#pragma once\nnamespace legacy { int dep_anchor(); int stays_fn(); }\n",
            ),
            (
                "own.h",
                "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy { namespace sys { char m(int); } }\n",
            ),
            (
                "a.cpp",
                "#include \"own.h\"\nnamespace legacy { namespace sys { char m(int) { return 1; } } }\n\
                 int legacy::stays_fn() {\n  using namespace sys;\n  return m(1);\n}\n",
            ),
        ],
        &["a.cpp"],
    );
    assert!(all_ok(&clang), "{clang:?}\n{patch}");
    assert!(v.starts_with("verified"), "{v}\n{patch}");
}

/// The corpus's residual DIR shape (CommandLine.cpp, Process.cpp, YAMLParser.cpp,
/// xxhash.cpp, ...): a TU directive followed by a directive whose target is
/// written relative to it (`using namespace sys;` found through `legacy`). Both
/// nominees keep a part on each side. Expected after a fix: every nomination kept,
/// verify accepts.
#[test]
fn zz_tu_directive_followed_by_a_relative_directive() {
    let (patch, clang, v) = zz_run(
        "follower-relative",
        &[
            (
                "dep/keep.h",
                "#pragma once\nnamespace legacy { int dep_anchor(); namespace sys { int stays_sys(); } }\n",
            ),
            (
                "own.h",
                "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy { int owned_fn(); namespace sys { int moving_sys(); } }\n",
            ),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\nusing namespace sys;\n\
                 namespace legacy { int owned_fn() { return 1; } namespace sys { int moving_sys() { return 2; } } }\n\
                 int user() { return owned_fn() + dep_anchor() + stays_sys() + moving_sys(); }\n",
            ),
        ],
        &["a.cpp"],
    );
    assert!(all_ok(&clang), "{clang:?}\n{patch}");
    assert!(v.starts_with("verified"), "{v}\n{patch}");
}
