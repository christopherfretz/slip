//! Programs for the friend of a dependency (WP-739). `other.cpp` can always move.
use std::fs;
use std::path::PathBuf;
use std::process::Command;

type Files = &'static [(&'static str, &'static str)];
const MODES: [&[&str]; 3] = [&["--judged-control"], &["--site-ladders"], &[]];
const OTHER: &str = "namespace legacy { struct Other { int v = 7; }; }\nint other() { return legacy::Other{}.v; }\n";
const OTHER_IMAGE: &str = "+namespace acme { struct Other { int v = 7; }; }";

struct Run {
    stop: String,
    patch: String,
}

fn migrate(tag: &str, files: Files, options: &[&str]) -> Run {
    let name = format!("{tag}{}", options.concat());
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("zz-review-579").join(name);
    let _ = fs::remove_dir_all(&root);
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    let at = |p: &str| root.join(p).to_str().unwrap().to_owned();
    let mut db = Vec::new();
    for (file, text) in files.iter().chain([&("other.cpp", OTHER)]) {
        fs::write(src.join(file), text).unwrap();
        if file.ends_with(".cpp") {
            let (dir, file) = (at("src"), at(&format!("src/{file}")));
            db.push(format!(
                "{{\"directory\":\"{dir}\",\"file\":\"{file}\",\"arguments\":[\"/usr/bin/clang++\",\"-std=c++23\",\"-I{dir}\",\"-c\",\"{file}\"]}}"
            ));
        }
    }
    fs::write(src.join("compile_commands.json"), format!("[{}]", db.join(","))).unwrap();
    fs::write(root.join("policy"), "").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_slip"))
        .env("SLIP_HARNESS", "1")
        .args(["migrate", "run", "-j", "1", "--from", "legacy", "--to", "acme"])
        .args(["--judge-rounds", "5"])
        .args(options)
        .args(["--policy", &at("policy"), "--db", &at("src/compile_commands.json")])
        .args(["--owned", &at("src"), "--readonly", &at("src/dep"), "--store", &at("store")])
        .args(["--summary", &at("summary.json"), "--relative-to", &at("src")])
        .args(["--patch", &at("final.patch"), "--vfs", &at("vfs.json")])
        .output()
        .unwrap();
    Run {
        stop: String::from_utf8_lossy(&out.stdout).into_owned(),
        patch: fs::read_to_string(root.join("final.patch")).unwrap_or_default(),
    }
}

/// The base of this change publishes `other.cpp` here; the head publishes nothing.
#[test]
fn zz_579_publishes_friend_function_whose_owned_definition_reads_the_member() {
    let run = migrate(
        "friend_function_whose_owned_definition_reads_the_member",
        &[
            (
                "dep/dep.h",
                "#pragma once\nnamespace legacy { int g(int); }\nnamespace acme { namespace legacy { inline int g(int) { return 9; } }\n }\n",
            ),
            (
                "a.h",
                "#pragma once\nnamespace legacy { int g(int); class A { friend int g(int); int v = 7; public: A() { } }; }\n",
            ),
            (
                "m.cpp",
                "#include \"dep/dep.h\"\n#include \"a.h\"\nnamespace legacy { int g(int) { return A().v; } }\nint main() { return ::legacy::g(1); }\n",
            ),
            ("lacks.cpp", "#include \"a.h\"\nint lacks() { return sizeof(legacy::A) ? 0 : 1; }\n"),
        ],
        MODES[0],
    );
    assert!(run.patch.contains(OTHER_IMAGE), "{}: {}", run.stop, run.patch);
}

/// The base of this change publishes `other.cpp` here; the head publishes nothing.
#[test]
fn zz_579_publishes_adl_from_a_third_namespace_function_template() {
    let run = migrate(
        "adl_from_a_third_namespace_function_template",
        &[
            (
                "dep/dep.h",
                "#pragma once\nnamespace legacy { template <class V> int fun(V x) { return x.v; } }\nnamespace third { template <class T> int call(T t) { return fun(t); } }\n",
            ),
            (
                "a.h",
                "#pragma once\nnamespace legacy { template <class V> int fun(V);\nclass A { friend int fun<>(A); int v = 7; public: A() { } }; }\n",
            ),
            (
                "m.cpp",
                "#include \"dep/dep.h\"\n#include \"a.h\"\nint main() { return third::call(::legacy::A()); }\n",
            ),
            ("lacks.cpp", "#include \"a.h\"\nint lacks() { return sizeof(legacy::A) ? 0 : 1; }\n"),
        ],
        MODES[0],
    );
    assert!(run.patch.contains(OTHER_IMAGE), "{}: {}", run.stop, run.patch);
}

/// The base of this change publishes `other.cpp` here; the head publishes nothing.
#[test]
fn zz_579_publishes_adl_from_a_third_namespace_class_template() {
    let run = migrate(
        "adl_from_a_third_namespace_class_template",
        &[
            (
                "dep/dep.h",
                "#pragma once\nnamespace legacy { template <class V> class Storage { template <class U> static auto see(U u, int) -> decltype(u.v) { return u.v; }\n  template <class U> static int see(U, long) { return 9; }\npublic: static int get() { return see(V(), 0); } }; template <class V> int fun(V) { return Storage<V>::get(); } }\nnamespace third { template <class T> int call(T t) { return fun(t); } }\n",
            ),
            (
                "a.h",
                "#pragma once\nnamespace legacy { template <class V> class Storage;\nclass A { friend class Storage<A>; int v = 7; public: A() { } }; }\n",
            ),
            (
                "m.cpp",
                "#include \"dep/dep.h\"\n#include \"a.h\"\nint main() { return third::call(::legacy::A()); }\n",
            ),
            ("lacks.cpp", "#include \"a.h\"\nint lacks() { return sizeof(legacy::A) ? 0 : 1; }\n"),
        ],
        MODES[0],
    );
    assert!(run.patch.contains(OTHER_IMAGE), "{}: {}", run.stop, run.patch);
}

/// The base of this change publishes `other.cpp` here; the head publishes nothing.
#[test]
fn zz_579_publishes_friend_of_a_class_template_that_returns_an_owned_class() {
    let run = migrate(
        "friend_of_a_class_template_that_returns_an_owned_class",
        &[
            (
                "dep/dep.h",
                "#pragma once\nnamespace legacy { template <class V> V r(int); template <class V> int rd(V x) { return x.v; } template <class V> V r(int) { return V(); } }\n",
            ),
            (
                "a.h",
                "#pragma once\nnamespace legacy { struct Arg { int v = 7; }; template <class V> V r(int); template <class Q> class A { friend Arg r<Arg>(int); int v = 7; public: A() {} }; }\n",
            ),
            (
                "m.cpp",
                "#include \"dep/dep.h\"\n#include \"a.h\"\nint main() { return ::legacy::rd(::legacy::r<::legacy::Arg>(1)) + 0 * sizeof(::legacy::A<int>); }\n",
            ),
            (
                "lacks.cpp",
                "#include \"a.h\"\nint lacks() { return sizeof(legacy::A<int>) ? 0 : 1; }\n",
            ),
        ],
        MODES[0],
    );
    assert!(run.patch.contains(OTHER_IMAGE), "{}: {}", run.stop, run.patch);
}

/// The base of this change publishes `other.cpp` here; the head publishes nothing.
#[test]
fn zz_579_publishes_header_that_is_entered_twice() {
    let run = migrate(
        "header_that_is_entered_twice",
        &[
            (
                "dep/dep.h",
                "#pragma once\nnamespace legacy { template <class V> class Storage { template <class U> static auto see(U u, int) -> decltype(u.v) { return u.v; }\n  template <class U> static int see(U, long) { return 9; }\npublic: static int get() { return see(V(), 0); } }; }\n",
            ),
            (
                "a.h",
                "#ifndef ONCE\n#define ONCE\n#ifdef WITH\n#include \"dep/dep.h\"\n#endif\nnamespace legacy { template <class V> class Storage; class A { friend class Storage<A>; int v = 7; public: A() { } }; }\n#else\ninline int again() { return 1; }\n#endif\n",
            ),
            (
                "m.cpp",
                "#define WITH\n#include \"a.h\"\n#include \"a.h\"\nint main() { return ::legacy::Storage<::legacy::A>::get(); }\n",
            ),
            ("lacks.cpp", "#include \"a.h\"\nint lacks() { return sizeof(legacy::A) ? 0 : 1; }\n"),
        ],
        MODES[0],
    );
    assert!(run.patch.contains(OTHER_IMAGE), "{}: {}", run.stop, run.patch);
}

/// The base of this change publishes `other.cpp` here; the head publishes nothing.
#[test]
fn zz_579_publishes_ladders_owned_argument_with_a_twin_in_the_destination() {
    let run = migrate(
        "ladders_owned_argument_with_a_twin_in_the_destination",
        &[
            (
                "dep/dep.h",
                "#pragma once\nnamespace legacy { template <class V, class W> class Two { template <class U> static auto see(U u, int) -> decltype(u.v) { return u.v; }\n  template <class U> static int see(U, long) { return 9; }\npublic: static int get() { return see(V(), 0); } }; }\nnamespace acme { class C {}; }\n",
            ),
            (
                "a.h",
                "#pragma once\nnamespace legacy { template <class V, class W> class Two; class C {};\nclass A { friend class Two<A, C>; int v = 7; public: A() { } }; }\n",
            ),
            (
                "m.cpp",
                "#include \"dep/dep.h\"\n#include \"a.h\"\nint main() { return ::legacy::Two<::legacy::A, ::legacy::C>::get(); }\n",
            ),
            ("lacks.cpp", "#include \"a.h\"\nint lacks() { return sizeof(legacy::A) ? 0 : 1; }\n"),
        ],
        MODES[1],
    );
    assert!(run.patch.contains(OTHER_IMAGE), "{}: {}", run.stop, run.patch);
}

/// The base of this change publishes `other.cpp` here; the head publishes nothing.
#[test]
fn zz_579_publishes_ladders_template_that_reads_its_pretty_name() {
    let run = migrate(
        "ladders_template_that_reads_its_pretty_name",
        &[
            (
                "dep/dep.h",
                "#pragma once\nnamespace legacy { template <class V> class Storage { public: static int get() { return V().v + 0 * sizeof(__PRETTY_FUNCTION__); } }; }\n",
            ),
            (
                "a.h",
                "#pragma once\nnamespace legacy { template <class V> class Storage;\nclass A { friend class Storage<A>; int v = 7; public: A() { } }; }\n",
            ),
            (
                "m.cpp",
                "#include \"dep/dep.h\"\n#include \"a.h\"\nint main() { return ::legacy::Storage<::legacy::A>::get(); }\n",
            ),
            ("lacks.cpp", "#include \"a.h\"\nint lacks() { return sizeof(legacy::A) ? 0 : 1; }\n"),
        ],
        MODES[1],
    );
    assert!(run.patch.contains(OTHER_IMAGE), "{}: {}", run.stop, run.patch);
}

/// The key of the friend is local to its unit: the fold finds it among the local entities.
#[test]
fn zz_579_a_friend_with_internal_linkage_moves_its_class() {
    for (tag, files) in [
        (
            "a_friend_with_internal_linkage_moves_its_class-0",
            &[
                (
                    "dep/dep.h",
                    "#pragma once\nnamespace legacy { static int g(int x) { return x; } }\n",
                ),
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { static int g(int);\nclass A { friend int g(int); int v = 7; public: A() { } }; }\n",
                ),
                (
                    "m.cpp",
                    "#include \"dep/dep.h\"\n#include \"a.h\"\nint main() { return legacy::g(7); }\n",
                ),
            ] as Files,
        ),
        (
            "a_friend_with_internal_linkage_moves_its_class-1",
            &[
                (
                    "dep/dep.h",
                    "#pragma once\nnamespace legacy { static int g(int x) { return x; } }\n",
                ),
                (
                    "a.h",
                    "#pragma once\n#include \"dep/dep.h\"\nnamespace legacy { \nclass A { friend int g(int); int v = 7; public: A() { } }; }\n",
                ),
                (
                    "m.cpp",
                    "#include \"dep/dep.h\"\n#include \"a.h\"\nint main() { return legacy::g(7); }\n",
                ),
                (
                    "lacks.cpp",
                    "#include \"a.h\"\nint lacks() { return sizeof(legacy::A) ? 0 : 1; }\n",
                ),
            ] as Files,
        ),
    ] {
        for options in MODES {
            let run = migrate(tag, files, options);
            assert!(
                run.patch.contains("friend int legacy::g(int);"),
                "{tag} {options:?} {}: {}",
                run.stop,
                run.patch
            );
        }
    }
}

/// The only read-only declaration is at block scope, and the friend is written with its path.
#[test]
fn zz_579_a_block_scope_declaration_of_the_dependency_is_enough() {
    for (tag, files) in [
        (
            "a_block_scope_declaration_of_the_dependency_is_enough-0",
            &[
                (
                    "dep/dep.h",
                    "#pragma once\nnamespace legacy { inline int call() { int g(); return g(); } }\n",
                ),
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { int g(); class A { friend int g(); int v = 7; public: A() { } }; }\n",
                ),
                (
                    "m.cpp",
                    "#include \"a.h\"\n#include \"dep/dep.h\"\nnamespace legacy { int g() { return A().v; } }\nint main() { return sizeof(legacy::A) ? legacy::call() : 0; }\n",
                ),
            ] as Files,
        ),
        (
            "a_block_scope_declaration_of_the_dependency_is_enough-1",
            &[
                (
                    "dep/dep.h",
                    "#pragma once\nnamespace legacy { inline int call() { int g(); return g(); } }\n",
                ),
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { int g(); class A { friend int g(); int v = 7; public: A() { } }; }\n",
                ),
                (
                    "m.cpp",
                    "#include \"a.h\"\n#include \"dep/dep.h\"\nnamespace legacy { int g() { return A().v; } }\nint main() { return sizeof(legacy::A) ? legacy::call() : 0; }\n",
                ),
                (
                    "lacks.cpp",
                    "#include \"a.h\"\nint lacks() { return sizeof(legacy::A) ? 0 : 1; }\n",
                ),
            ] as Files,
        ),
    ] {
        for options in MODES {
            let run = migrate(tag, files, options);
            assert!(
                run.patch.contains("friend int legacy::g();"),
                "{tag} {options:?} {}: {}",
                run.stop,
                run.patch
            );
        }
    }
}

/// No declaration before the friend line but a friend and one at block scope.
#[test]
fn zz_579_a_friend_and_a_block_scope_declaration_are_not_found() {
    for options in MODES {
        let run = migrate(
            "not-found",
            &[
                (
                    "dep/dep.h",
                    "#pragma once\nnamespace legacy { struct D { friend int g(); }; }\nnamespace legacy { inline int call() { int g(); return g(); } }\n",
                ),
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { class A { friend int g(); int v = 7; public: A() { } }; }\n",
                ),
                (
                    "m.cpp",
                    "#include \"dep/dep.h\"\n#include \"a.h\"\nnamespace legacy { int g() { return A().v; } }\nint main() { return sizeof(legacy::A) ? legacy::call() : 0; }\n",
                ),
            ],
            options,
        );
        assert!(run.patch.contains(OTHER_IMAGE), "{options:?} {}: {}", run.stop, run.patch);
        assert!(!run.patch.contains("+++ a.h"), "{options:?}: {}", run.patch);
    }
}
