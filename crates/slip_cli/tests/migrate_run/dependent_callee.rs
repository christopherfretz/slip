//! WP-973 (`spec/landed/migrate/WP-973.md`): the callee `name<...>` of a dependent call in a
//! template that moves is written with the path of what its definition found, and the judge
//! decides.
//!
//! The programs are reduced from real code. `run` builds the sources and the image with each
//! compiler and compares what they return.
use super::conflict_list::{at, items, run_with, strings, what};
use super::wp463_ladders::rows;
use super::wp636_stays::same_value;
use super::*;

const STANDARDS: [&str; 2] = ["c++17", "gnu++23"];
const LIB: &str = "namespace old {\nstruct Nano {}; struct Micro {};\n\
                   template <class A, class B> long conv(long v) { return v / 1000; }\n}\n";
/// The path of the callee, with the template arguments, which have theirs without this rule.
const PATH: &str = "return ::old::conv<::old::Nano, ::old::Micro>(ns);";

/// `m.cpp` after its include: the class template with `member`, `rest`, and what `main` returns.
fn program(member: &str, rest: &str, value: &str) -> String {
    format!(
        "namespace old {{ namespace proj {{\n\
         template <class T> struct Waiter {{ {member} long f(); }};\n\
         template <class T> long Waiter<T>::f() {{ return conv<Nano, Micro>(ns); }}\n\
         {rest}\n}} }}\nint main() {{ return (int)({value}); }}\n"
    )
}

struct Ran {
    root: case_scratch::Scratch,
    code: i32,
    out: String,
}

/// One run from `old` to `neu`. `lib` is the read-only `dep/lib.h`, and `body` returns `value`
/// before and after.
fn run(tag: &str, lib: &str, body: &str, standard: &str, value: i32) -> Ran {
    let root = test_root(&format!("wp973-{tag}-{standard}"));
    let lib = format!("#pragma once\n{lib}");
    let main = format!("#include \"dep/lib.h\"\n{body}");
    let (code, summary, out) = run_with(&root, &main, "", &[("dep/lib.h", &lib)], (standard, "1"));
    same_value(standard, &root, &summary, value);
    Ran { root, code, out }
}

impl Ran {
    fn patch(&self) -> String {
        fs::read_to_string(self.root.join("final.patch")).unwrap_or_default()
    }

    /// The run publishes, and the image has `text`.
    #[track_caller]
    fn writes(&self, text: &str) {
        assert_eq!(self.code, 0, "{}", self.out);
        let patch = self.patch();
        assert!(patch.lines().any(|l| l.starts_with('+') && l.contains(text)), "{text}\n{patch}");
    }

    /// Nothing is published, and there is one cause, at the call. What was tried there.
    #[track_caller]
    fn refused(&self) -> Vec<String> {
        assert_eq!((self.code, &*self.patch()), (1, ""), "{}", self.out);
        let list = fs::read(self.root.join("rounds/conflicts.json")).unwrap();
        let list = json::parse(&list).unwrap();
        let [item] = items(&list) else { panic!("{list:?}") };
        assert_eq!((at(item).0, at(item).1), ("m.cpp", 4), "{:?} {item:?}", what(item));
        let tried = rows(item, "tried").iter();
        tried
            .map(|t| {
                assert!(!strings(t, "refuted_by").is_empty(), "{item:?}");
                get_str(t, "spelling").unwrap().to_string()
            })
            .collect()
    }
}

/// §1: an instantiation calls what the definition found.
#[test]
fn wp973_the_callee_of_an_instantiated_template_gets_its_path() {
    let body =
        program("T ns = 5000;", "long use() { return Waiter<long>().f(); }", "old::proj::use()");
    for standard in STANDARDS {
        run("instantiated", LIB, &body, standard, 5).writes(PATH);
    }
}

/// §1: nothing instantiates the template, so no judgment could ask for the path later. GCC
/// refuses the bare name in the image where it stands.
#[test]
fn wp973_the_callee_of_a_template_without_an_instance_gets_its_path() {
    let body = program("T ns = 5000;", "long other() { return 1; }", "old::proj::other() - 1");
    for standard in STANDARDS {
        run("uninstantiated", LIB, &body, standard, 0).writes(PATH);
    }
}

/// §1: the path is the one that the callee has where no argument is dependent. That one is
/// written as before, with the same patch.
#[test]
fn wp973_a_callee_without_a_dependent_argument_is_written_as_before() {
    let body = program("long ns = 5000;", "long other() { return 1; }", "old::proj::other() - 1");
    let ran = run("no-dependent-argument", LIB, &body, "c++17", 0);
    ran.writes(PATH);
    let patch = "--- m.cpp\n+++ m.cpp\n@@ -1,7 +1,7 @@\n #include \"dep/lib.h\"\n\
                 -namespace old { namespace proj {\n+namespace neu { namespace proj {\n \
                 template <class T> struct Waiter { long ns = 5000; long f(); };\n\
                 -template <class T> long Waiter<T>::f() { return conv<Nano, Micro>(ns); }\n\
                 +template <class T> long Waiter<T>::f() \
                 { return ::old::conv<::old::Nano, ::old::Micro>(ns); }\n \
                 long other() { return 1; }\n } }\n\
                 -int main() { return (int)(old::proj::other() - 1); }\n\
                 +int main() { return (int)(neu::proj::other() - 1); }\n";
    assert_eq!(ran.patch(), patch);
}

/// A class whose namespace has a function of the name for it. `convert` is a member of it.
fn with_other(convert: &str) -> String {
    format!(
        "{LIB}namespace other {{\nstruct Tag {{ {convert} }};\n\
         template <class A, class B> long conv(Tag) {{ return 7; }}\n}}\n"
    )
}

/// §2: one instantiation needs the path and the other the bare name, so neither form is right.
/// The item is at the call and has both.
#[test]
fn wp973_a_callee_that_needs_two_forms_is_listed_with_both() {
    let body = program(
        "T ns;",
        "long use() { return Waiter<long>{5000}.f() + Waiter<other::Tag>{}.f(); }",
        "old::proj::use()",
    );
    for standard in STANDARDS {
        let tried = run("two-forms", &with_other(""), &body, standard, 12).refused();
        assert_eq!(tried, ["::old::conv", "conv"]);
    }
}

/// §2: the path would compile and call another function, which returns another value. The judge
/// refuses it, and the bare name is published. Before C++20 a bare name that finds no template is
/// none (`[temp.names]`), so GCC takes no image with it.
#[test]
fn wp973_a_callee_that_the_argument_finds_goes_back_to_its_name() {
    let body =
        program("T ns;", "long use() { return Waiter<other::Tag>{}.f(); }", "old::proj::use()");
    let lib = with_other("operator long() const { return 1000; }");
    run("by-argument", &lib, &body, "gnu++23", 7)
        .writes("return conv<::old::Nano, ::old::Micro>(ns);");
}

/// §1: what the definition found is in two namespaces, or on both sides of the move. No one
/// path has all of it, so none is written.
#[test]
fn wp973_a_set_in_two_namespaces_or_on_two_sides_has_no_path() {
    let more = "template <class A, class B> long conv(const char *) { return 3; }";
    let two = format!("{LIB}namespace old {{ namespace two {{ {more} }} using namespace two; }}\n");
    let use_it = "long use() { return Waiter<long>().f(); }";
    let body = program("T ns = 5000;", use_it, "old::proj::use()");
    for standard in STANDARDS {
        for (tag, lib, body) in [
            ("two-namespaces", &two, body.clone()),
            ("two-sides", &LIB.to_string(), format!("namespace old {{ {more} }}\n{body}")),
        ] {
            let ran = run(tag, lib, &body, standard, 5);
            println!("{tag} {standard}: {} {} {}", ran.code, ran.patch(), ran.out);
            let list = fs::read_to_string(ran.root.join("rounds/conflicts.json")).unwrap();
            assert!(!list.contains("::old::conv"), "{list}");
        }
    }
}
