//! A header befriends a function, a class or a template of a dependency, or a
//! specialization of one, and its readers see different declarations of it.
//! The class moves if each of them can write the friend's path and one of them
//! has the dependency's declaration (WP-739).
use super::dependency_friend_programs::{End, Files, Moves, Nothing, Stays, check_main};
use super::dependency_friends::{MODES, OTHER_IMAGE, STANDARDS, assert_writes, migrate};
use super::wp463_ladders::rows;
use super::*;

/// Returns the member, or 9 without access to it.
const SEE: &str = "template <class U> static auto see(U u, int) -> decltype(u.v) { return u.v; }
  template <class U> static int see(U, long) { return 9; }";
const AHEAD: &str = "template <class V> class Storage;";
const FRIEND: &str = "friend class Storage<A>;";
const MOVED: &str = "friend class ::legacy::Storage<A>;";
const USE: &str = "int main() { return legacy::Storage<legacy::A>::get(); }\n";
/// `dep/dep.h` before the header with the class, and after it.
const BEFORE: &str = "#include \"dep/dep.h\"\n#include \"a.h\"\n";
const AFTER: &str = "#include \"a.h\"\n#include \"dep/dep.h\"\n";
/// A reader that never sees `dep/dep.h`.
const LACKS: &str = "#include \"a.h\"\nint lacks() { return sizeof(legacy::A) ? 0 : 1; }\n";

fn storage(namespace: &str) -> String {
    format!(
        "namespace {namespace} {{ template <class V> class Storage {{ {SEE}
public: static int get() {{ return see(V(), 0); }} }}; }}\n"
    )
}

fn header(ahead: &str, friends: &str) -> String {
    format!(
        "#pragma once\nnamespace legacy {{ {ahead}\nclass A {{ {friends} int v = 7; public: A() {{ }} }}; }}\n"
    )
}

/// Checks the program in each mode at C++23, with `a.h` first in `files`. The tests
/// that move every form of friend run at each standard: no end depends on it.
fn check(tag: &str, dep: &str, main: &str, files: Files<'_>, ends: [End; 3]) {
    check_main("c++23", tag, dep, main, files, ends);
}

/// Each form of friend, with four readers: the definition before the header and
/// used, after it and used, after it and not used, and no definition at all.
/// `main` is 7 only if each entity still reads the member of its class.
#[test]
fn each_form_moves_whatever_a_reader_sees_of_the_dependency() {
    let forms = [
        ("One", "template <class V> class One;", "friend class One<AOne>;"),
        ("Two", "template <class V> class Two;", "friend class legacy::Two<ATwo>;"),
        ("Three", "template <class V> class Three;", "template <class V> friend class Three;"),
        ("Four", "class Four;", "friend class Four;"),
        ("five", "template <class V> int five(V);", "friend int five<>(Afive);"),
        ("six", "template <class V> int six(V);", "friend int six<Asix>(Asix);"),
        ("seven", "template <class V> int seven(V);", "template <class V> friend int seven(V);"),
    ];
    let (mut dep, mut header, mut sum) = (String::new(), "#pragma once\n".to_owned(), Vec::new());
    for (n, ahead, friend) in forms {
        let a = format!("legacy::A{n}");
        let get = "static int get() { return see(V(), 0); }";
        let (definition, call) = match n {
            "Four" => (
                format!("class Four {{ {SEE}\npublic: template <class V> {get} }};"),
                format!("legacy::Four::get<{a}>()"),
            ),
            "One" | "Two" | "Three" => (
                format!("template <class V> class {n} {{ {SEE}\npublic: {get} }};"),
                format!("legacy::{n}<{a}>::get()"),
            ),
            _ => (
                format!("template <class V> int {n}(V x) {{ return x.v; }}"),
                format!("legacy::{n}({a}())"),
            ),
        };
        writeln!(dep, "namespace legacy {{ {definition} }}").unwrap();
        writeln!(
            header,
            "namespace legacy {{ {ahead}\nclass A{n} {{ {friend} int v = 7; public: A{n}() {{ }} }}; }}"
        )
        .unwrap();
        sum.push(call);
    }
    let sum = format!("({} == 49 ? 7 : 8)", sum.join(" + "));
    let main = format!("{BEFORE}int after();\nint main() {{ return after() == 7 ? {sum} : 8; }}\n");
    let after = format!("{AFTER}int after() {{ return {sum}; }}\n");
    let unused = format!("{AFTER}int unused() {{ return sizeof(legacy::AOne) ? 0 : 1; }}\n");
    let lacks = LACKS.replace("legacy::A", "legacy::AOne");
    let files =
        [("a.h", &*header), ("after.cpp", &after), ("unused.cpp", &unused), ("lacks.cpp", &lacks)];
    let written = [
        ("One", "friend class ::legacy::One<AOne>;"),
        ("Two", "friend class legacy::Two<ATwo>;"),
        ("Three", "template <class V> friend class ::legacy::Three;"),
        ("Four", "friend class ::legacy::Four;"),
        ("five", "friend int legacy::five<>(Afive);"),
        ("six", "friend int legacy::six<Asix>(Asix);"),
        ("seven", "template <class V> friend int legacy::seven(V);"),
    ];
    for standard in STANDARDS {
        for options in MODES {
            let run = migrate(standard, "readers-forms", &dep, &main, &files, options);
            assert_eq!(run.stop(), "refusal_free", "{options:?}: {:?}", run.summary);
            let image = fs::read_to_string(run.root.join("image/a.h")).unwrap();
            for (n, friend) in written {
                let (before, class) = image.split_once(&format!("class A{n} {{ ")).unwrap();
                let (_, inside) = before.rsplit_once("namespace ").unwrap();
                assert!(inside.starts_with("acme {"), "{n} {options:?}: {image}");
                assert!(class.starts_with(friend), "{n} {options:?}: {image}");
            }
        }
    }
}

/// One reader alone, which does not use the template or has it after the header.
#[test]
fn one_reader_that_has_only_the_headers_own_declaration_first_moves_the_class() {
    let header = header(AHEAD, FRIEND);
    let unused = "int main() { legacy::A a; (void)a; return 7; }\n";
    for (tag, main) in [
        ("after-used", format!("{AFTER}{USE}")),
        ("before-unused", format!("{BEFORE}{unused}")),
        ("after-unused", format!("{AFTER}{unused}")),
    ] {
        check(tag, &storage("legacy"), &main, &[("a.h", &*header)], [Moves(MOVED); 3]);
    }
}

/// The dependency declares the template and an owned file defines it. The
/// template stays, listed as a dependency's, and its definition with it: it
/// still reads the member of the moved class.
#[test]
fn a_template_that_the_dependency_declares_and_an_owned_file_defines_stays() {
    let header = header(AHEAD, FRIEND);
    let own = format!("#pragma once\n#include \"a.h\"\n{}", storage("legacy"));
    let main = format!("#include \"dep/dep.h\"\n#include \"own.h\"\n{USE}");
    let files = [("a.h", &*header), ("own.h", &own), ("lacks.cpp", LACKS)];
    let dep = format!("namespace legacy {{ {AHEAD} }}\n");
    for standard in STANDARDS {
        for options in MODES {
            let run = migrate(standard, "readers-owned", &dep, &main, &files, options);
            assert_writes(&run, "readers-owned", &[OTHER_IMAGE]);
            assert!(run.patch.contains(MOVED), "{options:?}: {}", run.patch);
            assert!(!run.patch.contains("+++ own.h"), "{options:?}: {}", run.patch);
            let census = get_field(&run.summary, "stayer_census").unwrap();
            let by_rule = get_field(census, "by_rule").unwrap();
            assert_eq!(get_u64(by_rule, "S1:dependency"), Some(1), "{options:?}: {census:?}");
            // The ordinary run counts its stayers and lists none.
            if !options.is_empty() {
                let [stay] = rows(census, "rows") else { panic!("{options:?}: {census:?}") };
                assert_eq!(get_str(stay, "name"), Some("legacy::Storage"));
                assert_eq!(get_str(stay, "rule"), Some("S1:dependency"));
            }
        }
    }
}

/// One reader cannot write the path: the dependency's own friend declaration is
/// the only one that it has, or it has none. There `::legacy::K` names nothing,
/// so the class stays for all, although another reader has the declaration.
#[test]
fn a_class_stays_if_one_reader_finds_no_declaration_of_the_friend() {
    let class = format!(
        "class K {{ {SEE}\npublic: template <class V> static int get() {{ return see(V(), 0); }} }};"
    );
    let dep = format!("namespace legacy {{ {class} }}\n");
    let header = header("", "friend class K;");
    let main = format!("{BEFORE}int main() {{ return legacy::K::get<legacy::A>(); }}\n");
    let befriends = "#pragma once\nnamespace legacy { struct D { friend class K; }; }\n";
    let reader = format!("#include \"dep/befriends.h\"\n{LACKS}");
    let files = [("a.h", &*header), ("dep/befriends.h", befriends), ("lacks.cpp", &reader)];
    check("befriended-only", &dep, &main, &files, [Stays; 3]);
    let files = [("a.h", &*header), ("lacks.cpp", LACKS)];
    check("undeclared", &dep, &main, &files, [Stays; 3]);
}

/// A class template befriends a function that the dependency declares. It moves
/// if one reader or two instantiate it. It stays if the only declaration that a
/// reader has before the class is a friend, or if there is none before it.
#[test]
fn a_class_template_moves_if_each_reader_finds_the_function_it_befriends() {
    let header = "#pragma once\nnamespace legacy { template <class Q> class A { friend int h(); int v = 7; }; }\n";
    let main = |includes: &str| {
        format!(
            "{includes}namespace legacy {{ int h() {{ return A<int>{{}}.v; }} }}\n\
             int main() {{ return legacy::h(); }}\n"
        )
    };
    let reader = |includes: &str| {
        format!(
            "{includes}int reader() {{ return sizeof(legacy::A<char>) + sizeof(legacy::A<int>); }}\n"
        )
    };
    let declares = "namespace legacy { int h(); }\n";
    let befriends = "namespace legacy { struct D { friend int h(); }; }\n";
    let (before, after) = (&*reader(BEFORE), &*reader(AFTER));
    let moves = [Moves("friend int legacy::h();"); 3];
    for (tag, dep, files, ends) in [
        ("one", declares, vec![], moves),
        ("two", declares, vec![("reader.cpp", before)], moves),
        ("after", declares, vec![("reader.cpp", after)], [Stays; 3]),
        ("befriended", befriends, vec![], [Stays; 3]),
        ("befriended-two", befriends, vec![("reader.cpp", before)], [Stays; 3]),
    ] {
        let mut all = vec![("a.h", header)];
        all.extend(files);
        check(&format!("template-{tag}"), dep, &main(BEFORE), &all, ends);
    }
}

/// One of two friend lines for the same specialization comes from a macro.
#[test]
fn a_class_stays_if_one_of_its_friend_lines_is_a_macros() {
    let header = header(AHEAD, &format!("BEFRIEND(Storage<A>); {FRIEND}"))
        .replace("once\n", "once\n#define BEFRIEND(x) friend class x\n");
    let files = [("a.h", &*header), ("lacks.cpp", LACKS)];
    check("macro", &storage("legacy"), &format!("{BEFORE}{USE}"), &files, [Stays; 3]);
}

/// The parameter of the befriended function is an owned class, and not the one that
/// befriends it. GCC finds that name only with a path (`WP-718.md`), in each reader.
#[test]
fn a_friend_function_moves_with_a_parameter_of_another_owned_class() {
    let forms = [
        ("one(V)", "one<>(Arg)", "one(legacy::Arg())"),
        ("two(V)", "two<Arg>(Arg)", "two<legacy::Arg>(legacy::Arg())"),
        ("three(const V &)", "three<>(const Arg &)", "three(legacy::Arg())"),
        ("four(V *)", "four<>(Arg *)", "four((legacy::Arg *)0)"),
    ];
    let mut ahead = String::from("class A; class Arg { public: typedef A Type; };");
    let (mut dep, mut friends, mut calls) = (String::new(), String::new(), Vec::new());
    for (declared, friend, call) in forms {
        write!(ahead, " template <class V> int {declared};").unwrap();
        write!(friends, "friend int {friend}; ").unwrap();
        calls.push(format!("legacy::{call}"));
        let defined = declared.replace(')', " x)").replace(" * x", " *x").replace(" & x", " &x");
        let body = "{ (void)x; return typename V::Type().v; }";
        writeln!(dep, "namespace legacy {{ template <class V> int {defined} {body} }}").unwrap();
    }
    let header = header(&ahead, &friends);
    let sum = calls.join(" + ");
    let main = format!("{BEFORE}int main() {{ return {sum} == 28 ? 7 : 8; }}\n");
    let files = [("a.h", &*header), ("lacks.cpp", LACKS)];
    for standard in STANDARDS {
        for options in MODES {
            let run = migrate(standard, "readers-parameter", &dep, &main, &files, options);
            assert_writes(&run, "readers-parameter", &[OTHER_IMAGE]);
            for (_, friend, _) in forms {
                let (name, _) = friend.split_once('<').unwrap();
                let written = format!("friend int legacy::{name}<");
                assert!(run.patch.contains(&written), "{options:?}: {}", run.patch);
            }
        }
    }
}

/// The dependency's class befriends the template before the owned header declares it.
/// The template has a declaration that is no friend, but Kiln's chain of `Storage<A>`
/// has none before the friend line.
#[test]
fn a_template_that_the_dependency_only_befriends_is_found_by_its_own_declarations() {
    let dep = "namespace legacy { struct D { template <class V> friend class Storage; }; }\n";
    let header = header(AHEAD, FRIEND);
    let main = format!("{BEFORE}{}{USE}", storage("legacy"));
    for (tag, files) in [
        ("only-befriended-one", &[("a.h", &*header)][..]),
        ("only-befriended-two", &[("a.h", &*header), ("lacks.cpp", LACKS)][..]),
    ] {
        check(tag, dep, &main, files, [Moves(MOVED); 3]);
    }
}

/// The befriended template is an owned one that no dependency declares. It
/// stays for its own friend, which a macro names, and its class with it.
#[test]
fn a_class_stays_with_an_owned_template_that_stays() {
    let dep = "namespace legacy { class D { public: template <class V> static int d() { return V().q; } }; }\n";
    let header = header(&format!("class D; {AHEAD}"), FRIEND)
        .replace("once\n", "once\n#define BEFRIEND(x) friend class x\n");
    let own = format!(
        "#pragma once\n#include \"dep/dep.h\"\n#include \"a.h\"\n{}",
        storage("legacy").replace("public:", "BEFRIEND(D); int q = 1; public:")
    );
    let files = [("a.h", &*header), ("own.h", &own), ("lacks.cpp", LACKS)];
    check("held", dep, &format!("#include \"own.h\"\n{USE}"), &files, [Stays; 3]);
}

/// Without its path the friend would be the destination's own template.
#[test]
fn the_destinations_template_of_that_name_is_not_befriended() {
    let header = header(AHEAD, FRIEND);
    let files = [("a.h", &*header), ("lacks.cpp", LACKS)];
    let main = format!("{BEFORE}{USE}");
    let wrong = storage("acme").replace("see(V(), 0)", "9");
    for (tag, other) in [
        ("destination", wrong.clone()),
        ("destination-ahead", format!("namespace acme {{ {AHEAD} }}\n")),
        ("nearer", format!("namespace acme {{ {} }}\n", wrong.replace("acme", "legacy"))),
    ] {
        let dep = format!("{}{other}", storage("legacy"));
        let main = main.replace("legacy::", "::legacy::");
        check(tag, &dep, &main, &files, [Moves(MOVED); 3]);
    }
}

/// `--judged-control` publishes nothing for a function template behind a nearer
/// name, `rejected` until the stay rule of WP-726 is there: the first candidate
/// has no leading `::`, and its error is at the read in the dependency, which
/// asks for no other candidate of the friend.
#[test]
fn known_limit_the_engine_rejects_a_function_template_behind_a_nearer_name() {
    let ahead = "template <class V> int get(V);";
    let near =
        "namespace acme { namespace legacy { template <class V> int get(V) { return 9; } } }";
    let dep = format!(
        "namespace legacy {{ template <class V> int get(V x) {{ return x.v; }} }}\n{near}\n"
    );
    let main = format!("{BEFORE}int main() {{ return ::legacy::get(::legacy::A()); }}\n");
    for (tag, friend) in [
        ("near-deduced", "friend int get<>(A);"),
        ("near-written", "friend int get<A>(A);"),
        ("near-template", "template <class V> friend int get(V);"),
    ] {
        let header = header(ahead, friend);
        let ends = [Nothing("rejected"), Stays, Stays];
        check(tag, &dep, &main, &[("a.h", &*header), ("lacks.cpp", LACKS)], ends);
    }
}
