//! WP-964 (`spec/landed/migrate/WP-964.md`): a kept name of the global namespace that a
//! name of the destination would hide is written `::name`, if the judge accepts it.
//!
//! In each program the value differs with the entity that the name finds. `run`
//! builds the sources and the image with each compiler and compares it.
use super::conflict_list::{items, run_with, strings, what};
use super::wp463_ladders::rows;
use super::wp636_stays::same_value;
use super::*;

const STANDARDS: [&str; 2] = ["c++17", "c++23"];
const GLOBAL: &str = "inline int pick(unsigned char) { return 2; }\n";
const THERE: &str = "namespace neu { inline int pick(char) { return 1; } }\n";
const CALL: &str = "namespace old { inline int f() { unsigned char c = 0; return pick(c); } }\n";

struct Ran {
    root: case_scratch::Scratch,
    code: i32,
    out: String,
}

/// One run from `old` to `neu`. `dep` is the read-only `dep/neu.h`, `body` is `m.cpp`
/// after its include, and `main` has to return 0 before and after.
fn run(tag: &str, dep: &str, body: &str, others: &[(&str, &str)], standard: &str) -> Ran {
    let root = test_root(&format!("wp964-{tag}-{standard}"));
    let dep = format!("#pragma once\n{dep}");
    let main = format!("#include \"dep/neu.h\"\n{body}");
    let mut files = vec![("dep/neu.h", &*dep)];
    files.extend(others);
    let (code, summary, out) = run_with(&root, &main, "", &files, (standard, "1"));
    same_value(standard, &root, &summary, 0);
    Ran { root, code, out }
}

impl Ran {
    fn patch(&self) -> String {
        fs::read_to_string(self.root.join("final.patch")).unwrap_or_default()
    }

    /// The run publishes, and the image has each of `texts`.
    #[track_caller]
    fn writes(&self, texts: &[&str]) {
        assert_eq!(self.code, 0, "{}", self.out);
        let patch = self.patch();
        let added: Vec<_> = patch.lines().filter(|line| line.starts_with('+')).collect();
        for text in texts {
            assert!(added.iter().any(|line| line.contains(text)), "{text}\n{patch}");
        }
    }

    /// Nothing is published, and there is one cause. What was tried at its place.
    #[track_caller]
    fn refused(&self, class: &str) -> Vec<(String, Vec<String>)> {
        assert_eq!((self.code, &*self.patch()), (1, ""), "{}", self.out);
        let list = fs::read(self.root.join("rounds/conflicts.json")).unwrap();
        let list = json::parse(&list).unwrap();
        let [item] = items(&list) else { panic!("{list:?}") };
        assert_eq!(what(item)[0], class, "{item:?}");
        let tried = rows(item, "tried").iter().map(|t| {
            let kinds = strings(t, "refuted_by").iter().map(ToString::to_string).collect();
            (get_str(t, "spelling").unwrap().to_string(), kinds)
        });
        tried.collect()
    }
}

/// The global function is in a read-only header, or in an owned one that stays.
#[test]
fn wp964_a_hidden_global_function_is_called_from_the_root() {
    let main = "int main() { return old::f() - 2; }\n";
    for standard in STANDARDS {
        let dep = format!("{GLOBAL}{THERE}");
        run("read-only", &dep, &format!("{CALL}{main}"), &[], standard).writes(&["::pick(c)"]);
        let owned = format!("#pragma once\n{GLOBAL}");
        let body = format!("#include \"g.h\"\n{CALL}{main}");
        run("owned", THERE, &body, &[("g.h", &owned)], standard).writes(&["::pick(c)"]);
    }
}

/// Tag, the global declaration, the one of the destination, the body of `old::f`, and
/// the text of the image.
type Case = (&'static str, &'static str, &'static str, &'static str, &'static str);

/// All kinds of entities have the one way to a path.
#[test]
fn wp964_a_hidden_global_entity_of_each_kind_is_named_from_the_root() {
    let cases: [Case; 9] = [
        ("variable", "inline int limit = 2;", "inline int limit = 1;", "return limit;", "::limit;"),
        (
            "type",
            "struct Opt { int v = 2; };",
            "struct Opt { int v = 1; };",
            "Opt o; return o.v;",
            "{ ::Opt o;",
        ),
        (
            "elaborated",
            "struct Opt { int v = 2; };",
            "struct Opt { int v = 1; };",
            "struct Opt o; return o.v;",
            "struct ::Opt o;",
        ),
        (
            "member",
            "struct Opt { static int v() { return 2; } };",
            "struct Opt { static int v() { return 1; } };",
            "return Opt::v();",
            "return ::Opt::v();",
        ),
        ("alias", "using T = char[2];", "using T = char;", "return sizeof(T);", "sizeof(::T)"),
        ("enumerator", "enum { a, b, two };", "enum { two };", "return two;", "return ::two;"),
        (
            "function-template",
            "template <class T> int pick(T) { return 2; }",
            "template <class T> int pick(T) { return 1; }",
            "return pick<int>(0);",
            "::pick<int>(0)",
        ),
        (
            "class-template",
            "template <class T> struct Box { T v = 2; };",
            "template <class T> struct Box { T v = 1; };",
            "Box<int> b; return b.v;",
            "{ ::Box<int> b;",
        ),
        (
            "language-linkage",
            "extern \"C\" { inline int pick(unsigned char) { return 2; } }",
            "inline int pick(char) { return 1; }",
            "unsigned char c = 0; return pick(c);",
            "::pick(c)",
        ),
    ];
    for standard in STANDARDS {
        for (tag, global, there, body, text) in cases {
            let dep = format!("{global}\nnamespace neu {{ {there} }}\n");
            let body = format!(
                "namespace old {{ inline int f() {{ {body} }} }}\nint main() {{ return old::f() - 2; }}\n"
            );
            run(tag, &dep, &body, &[], standard).writes(&[text]);
        }
    }
}

/// An alias of the global namespace is the target of another alias, or of a directive.
#[test]
fn wp964_a_hidden_global_alias_is_the_target_from_the_root() {
    let dep = "namespace ext { inline int pick() { return 2; } }\nnamespace L = ext;\n\
               namespace neu { namespace L { inline int pick() { return 1; } } }\n";
    let main = "int main() { return old::f() - 2; }\n";
    for standard in STANDARDS {
        for (tag, body, text) in [
            (
                "alias-of-alias",
                "namespace old { namespace M = L; inline int f() { return M::pick(); } }\n",
                "namespace M = ::L;",
            ),
            (
                "directive",
                "namespace old { inline int f() { using namespace L; return pick(); } }\n",
                "using namespace ::L;",
            ),
        ] {
            run(tag, dep, &format!("{body}{main}"), &[], standard).writes(&[text]);
        }
    }
}

/// An unnamed namespace has no path of its own, and the names in it are found from the
/// namespace around it.
#[test]
fn wp964_a_name_of_an_unnamed_namespace_has_the_path_of_the_one_around_it() {
    let main = "int main() { return old::f() - 2; }\n";
    for standard in STANDARDS {
        let body = format!("namespace {{ {} }}\n{CALL}{main}", GLOBAL.trim_end());
        run("unnamed", THERE, &body, &[], standard).writes(&["::pick(c)"]);
        let dep = format!(
            "namespace ext {{ namespace {{ {} }} }}\n\
             namespace neu {{ namespace ext {{ inline int pick(char) {{ return 1; }} }} }}\n",
            GLOBAL.trim_end()
        );
        let call = CALL.replace("return pick", "return ext::pick");
        run("unnamed-in-ext", &dep, &format!("{call}{main}"), &[], standard)
            .writes(&["::ext::pick(c)"]);
    }
}

/// Two readers of one header step together. One of them has nothing that hides the name.
#[test]
fn wp964_a_reader_without_the_hiding_name_takes_the_path_too() {
    let global = format!("#pragma once\n{GLOBAL}");
    let shared = format!("#pragma once\n{CALL}");
    let other = "#include \"dep/g.h\"\n#include \"h.h\"\nint g() { return old::f(); }\n";
    let files = [("dep/g.h", &*global), ("h.h", &*shared), ("n.cpp", other)];
    let dep = format!("#include \"g.h\"\n{THERE}");
    let body = "#include \"h.h\"\nint g();\nint main() { return old::f() + g() - 4; }\n";
    for standard in STANDARDS {
        run("two-readers", &dep, body, &files, standard).writes(&["::pick(c)"]);
    }
}

/// `::pick` finds the function of the global namespace alone, and that is another one
/// than the call had. The judge refuses it, and the item says so. No record has the unit of
/// the `pick` that stays, so the item is a gap (WP-945).
#[test]
fn wp964_a_path_that_finds_another_function_is_refuted_and_listed() {
    let dep = format!("inline int pick(int) {{ return 5; }}\n{THERE}");
    let body = format!(
        "namespace {{ {} }}\n{CALL}int main() {{ return old::f() - 2; }}\n",
        GLOBAL.trim_end()
    );
    for standard in STANDARDS {
        let tried = run("refuted", &dep, &body, &[], standard).refused("proof");
        let spellings: Vec<_> = tried.iter().map(|t| &*t.0).collect();
        assert_eq!(spellings, ["pick", "::pick"], "{tried:?}");
        assert!(tried.iter().all(|t| t.1.iter().any(|kind| kind == "denotes_other")), "{tried:?}");
    }
}

/// The function comes from the class of the argument. `::pick` is another one, which the
/// call would accept, and it is not written.
#[test]
fn wp964_a_call_found_by_its_argument_is_not_written_from_the_root() {
    let dep = |there: &str| {
        format!(
            "namespace lib {{ struct A {{ operator int() const {{ return 0; }} }}; inline int pick(A) {{ return 3; }} }}\n\
             inline int pick(int) {{ return 2; }}\n{there}"
        )
    };
    let body = "namespace old { inline int f() { return pick(lib::A{}); } }\n\
                int main() { return old::f() - 3; }\n";
    for standard in STANDARDS {
        let ran = run("argument", &dep(THERE), body, &[], standard);
        ran.writes(&["return pick(lib::A{});"]);
        assert!(!ran.patch().contains("::pick"), "{}", ran.patch());
    }
}

/// The same with a function of the destination that is as good. `::lib::pick` would be
/// the path, and the planner has no offer for a call that its argument found.
#[test]
fn wp964_limit_a_call_found_by_its_argument_has_no_path() {
    let dep = "namespace lib { struct A {}; inline int pick(A) { return 3; } }\n\
               inline int pick(int) { return 2; }\n\
               namespace neu { inline int pick(lib::A) { return 1; } }\n";
    let body = "namespace old { inline int f() { return pick(lib::A{}); } }\n\
                int main() { return old::f() - 3; }\n";
    for standard in STANDARDS {
        let tried = run("limit-argument", dep, body, &[], standard).refused("spelling");
        assert_eq!(tried, []);
    }
}

/// Nothing in the destination has the name, so no judgment refuses it, and it stays.
#[test]
fn wp964_a_global_name_that_nothing_hides_keeps_its_text() {
    let dep = format!("{GLOBAL}namespace neu {{ inline int other(char) {{ return 1; }} }}\n");
    let body = format!("{CALL}int main() {{ return old::f() - 2; }}\n");
    for standard in STANDARDS {
        let ran = run("free", &dep, &body, &[], standard);
        let moved = CALL.trim_end().replace("namespace old", "namespace neu");
        ran.writes(&[&moved]);
        assert!(!ran.patch().contains("::pick"), "{}", ran.patch());
    }
}
