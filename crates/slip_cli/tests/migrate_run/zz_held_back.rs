//! What a reader of a reflected C function holds back in the engine.
use super::*;

/// The engine's run over `m.cpp`, `c.cpp`, `b.cpp` and the owned `t.h`; its
/// output and patch.
fn engine(tag: &str, linkage: &str) -> (String, String) {
    let root = test_root(&format!("zz-held-back-{tag}"));
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    for (name, text) in [
        ("dep/d.h", &format!("{linkage}void cv();\n")[..]),
        ("t.h", "#pragma once\nnamespace legacy { struct T { int v = 3; }; }\n"),
        (
            "m.cpp",
            "#include \"dep/d.h\"\n#include \"t.h\"\nnamespace legacy { struct M { int v = 3; };\n\
             int free() { return M{}.v; }\n\
             int h() { constexpr bool one = ^^::cv == ^^::cv; return one ? 7 : 50; } }\n",
        ),
        ("c.cpp", "#include \"t.h\"\nnamespace legacy { int k(T t) { return t.v; } }\n"),
        ("b.cpp", "namespace legacy { int other() { return 7; } }\n"),
    ] {
        fs::write(src.join(name), text).unwrap();
    }
    let units = ["m.cpp", "c.cpp", "b.cpp"];
    let cdb = write_cdb_standard(&src, oracle::oracle().as_command_word(), &units, "c++26");
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    args.extend(os(ENGINE.1));
    for (flag, path) in [
        ("--db", cdb),
        ("--owned", src.clone()),
        ("--readonly", src.join("dep")),
        ("--store", root.join("store")),
        ("--patch", root.join("patch")),
        ("--summary", root.join("summary.json")),
        ("--relative-to", src.clone()),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (_, out, err) = run_slip_env(&args, Some("1"));
    (format!("{out}\n{err}"), fs::read_to_string(root.join("patch")).unwrap_or_default())
}

/// `m.cpp` does not use `T`. With a C++ function all four files move.
#[test]
fn zz_control_a_reader_of_a_reflected_cxx_function_holds_back_nothing() {
    let (at, patch) = engine("control", "");
    for file in ["t.h", "m.cpp", "c.cpp", "b.cpp"] {
        assert!(patch.contains(&format!("+++ {file}")), "{file}: {at}\n{patch}");
    }
}

/// What the text says: the engine holds back the file of the reader. It holds
/// back the owned header that this file includes too, for every other file.
#[test]
fn zz_a_reader_of_a_reflected_c_function_holds_back_its_file_only() {
    let (at, patch) = engine("reader", "extern \"C\" ");
    assert!(!patch.contains("+++ m.cpp"), "{at}\n{patch}");
    assert!(patch.contains("+++ b.cpp"), "{at}\n{patch}");
    assert!(patch.contains("+++ t.h"), "t.h stays in legacy: {at}\n{patch}");
}
