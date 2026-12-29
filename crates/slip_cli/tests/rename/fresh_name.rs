//! `spec/landed/verify/WP-948.md`: a rename whose readers have keys that the
//! front end does not account for, equal in both images (the constraints of
//! the C++20 library). The rule's three conditions on the names, by the front
//! end's records and its own table, decide each such reader. The whole runs
//! whose images are built and run are in `wp957.rs`.

use slip_model::json::{self, Value};

use super::Tree;

/// A reader in which the library asks a constraint of pointers.
const COMPARE: &str = "#include <compare>\n\
    bool less(const int *a, const int *b) { return std::compare_three_way{}(a, b) < 0; }\n";

struct End {
    out: super::Out,
    /// The report's one `fresh_name` entry.
    facts: Option<Value>,
    /// Whether the source changed.
    written: bool,
}

fn renamed(name: &str, text: &str, from: &str, to: &str) -> End {
    renamed_with(name, text, (from, to), "", &[])
}

/// With `flags` on the command line and empty files at `headers`.
fn renamed_with(
    name: &str,
    text: &str,
    (from, to): (&str, &str),
    flags: &str,
    headers: &[&str],
) -> End {
    let t = Tree::new(&format!("wp948-{name}"));
    let text = format!("{COMPARE}{text}");
    t.write("src/a.cpp", &text);
    for header in headers {
        t.write(header, "");
    }
    t.db(&["src/a.cpp"]);
    t.write("cdb.json", &t.read("cdb.json").replace("c++17", &format!("c++20{flags}")));
    let plan = t.plan("store");
    let out = t.slip(&[
        "rename",
        "--plan",
        &plan,
        "--from",
        from,
        "--to",
        to,
        "--owned",
        "src",
        "--store",
        "store",
        "--report",
        "report.json",
        "--write",
    ]);
    let facts = std::fs::read(t.path("report.json")).ok().and_then(|bytes| {
        let report = json::parse(&bytes).unwrap();
        let rows = report.get("fresh_name")?.as_array()?;
        assert_eq!(rows.len(), 1, "{out:?}");
        Some(rows[0].clone())
    });
    End { facts, written: t.read("src/a.cpp") != text, out }
}

impl End {
    fn condition(&self, word: &str) -> [String; 3] {
        let c = self.facts.as_ref().unwrap_or_else(|| panic!("no facts: {:?}", self.out));
        let c = c.get(word).unwrap();
        ["state", "why", "name"]
            .map(|m| c.get(m).and_then(Value::as_str).unwrap_or_default().to_owned())
    }

    fn count(&self, word: &str) -> u64 {
        self.facts.as_ref().unwrap().get(word).unwrap().as_u64().unwrap()
    }

    /// Refused, nothing written, and the equal keys are all that speaks
    /// against the reader.
    #[track_caller]
    fn refused(&self) {
        assert!(self.out.has_line("state not_verified"), "{:?}", self.out);
        assert!(!self.written);
        assert!(self.count("keys") > 0, "{:?}", self.out);
    }

    #[track_caller]
    fn fails(&self, word: &str, why: &str, name: &str) {
        self.refused();
        assert_eq!(self.condition(word), ["fails", why, name], "{:?}", self.out);
    }

    /// Not released because the front end has a fixed meaning for `name`, and
    /// every other condition held.
    #[track_caller]
    fn only_n3_fails(&self, class: &str, name: &str) {
        self.refused();
        for word in ["n1", "n2", "records"] {
            assert_eq!(self.condition(word)[0], "holds", "{word} {:?}", self.out);
        }
        let [state, why, of] = self.condition("n3");
        assert_eq!((state.as_str(), of.as_str()), ("fails", name), "{:?}", self.out);
        assert!(why.starts_with("the front end has a fixed meaning for it: "), "{why}");
        assert!(why.contains(class), "{why}");
    }

    #[track_caller]
    fn released(&self) {
        assert!(self.out.has_line("state verified_by_outcome"), "{:?}", self.out);
        let line = "decided by records: 1, of which fresh_name: 1 readers, ";
        assert!(self.out.has_line(line), "{:?}", self.out);
        assert!(self.written);
        assert!(self.count("keys") > 0, "{:?}", self.out);
        for word in ["n1", "n2", "n3", "records"] {
            assert_eq!(self.condition(word), ["holds", "", ""], "{word} {:?}", self.out);
        }
    }
}

const F: &str = "namespace old { struct S {}; int f(S); }\nint x = f(old::S{});\n";

fn f_and(name: &str, more: &str) -> End {
    renamed(name, &format!("{F}{more}"), "old::f", "f2")
}

// Test 1.
fn plain(name: &str) -> End {
    f_and(name, "")
}

#[test]
fn wp948_a_fresh_name_is_decided_by_the_front_ends_table() {
    plain("plain").released();
}

#[test]
fn wp948_a_fresh_name_is_released() {
    plain("plain-r").released();
}

// Test 2.
const ANOTHER: &str = "namespace neu { int f(int); }\nint y = neu::f(1);\n";

#[test]
fn wp948_another_entity_of_the_old_name_is_decided_by_the_table() {
    f_and("another", ANOTHER).released();
}

#[test]
fn wp948_another_entity_of_the_old_name_is_released() {
    f_and("another-r", ANOTHER).released();
}

/// One rule for each entity, one request.
const OVERLOADS: &str = "namespace old { struct S {}; int f(S); int f(S, int); int f(S, long); }\n\
    int x = f(old::S{}) + old::f(old::S{}, 1) + f(old::S{}, 1L);\n";

#[test]
fn wp948_an_overload_set_is_decided_by_the_table() {
    let end = renamed("overloads", OVERLOADS, "old::f", "f2");
    assert!(end.out.stdout.contains(": rules 3, exempt 0\n"), "{:?}", end.out);
    end.released();
}

#[test]
fn wp948_an_overload_set_is_released() {
    renamed("overloads-r", OVERLOADS, "old::f", "f2").released();
}

// Test 3.
#[test]
fn wp948_a_dependent_call_that_is_never_instantiated() {
    let end = f_and("dependent", "template <class T> int g(T t) { return f(t); }\n");
    end.fails("n2", "a dependent name", "f");
}

/// The rename writes the dependent token itself, and every key is equal.
#[test]
fn wp948_a_dependent_call_that_finds_the_entity() {
    let end = f_and(
        "instantiated",
        "template <class T> int g(T t) { return f(t); }\nint z = g(old::S{});\n",
    );
    end.fails("n2", "a dependent name", "f2");
}

// Test 4.
#[test]
fn wp948_a_requirement_that_completes_a_class_that_asks_for_the_name() {
    let end = f_and(
        "completes",
        "template <class T> struct W { using X = decltype(f(T())); };\n\
         template <class T> concept C = requires { sizeof(W<T>); };\n\
         static_assert(C<old::S>);\n",
    );
    // `W::X` has other digests besides.
    assert!(end.out.has_line("state not_verified"), "{:?}", end.out);
    assert!(!end.written);
    assert_eq!(end.condition("n2"), ["fails", "a dependent name", "f2"]);
    assert_eq!(end.count("keys"), 0);
}

// Test 5.
#[test]
fn wp948_a_name_that_the_front_end_looks_up_without_a_token() {
    let end = renamed(
        "begin",
        "namespace old { struct S {}; int first(S); }\nint x = first(old::S{});\n\
         template <class T> void g() { for (auto i : T::template of<old::S>()) (void)i; }\n",
        "old::first",
        "begin",
    );
    end.only_n3_fails("TokenLess(RangeBegin)", "begin");
}

#[test]
fn wp948_a_name_that_the_library_has() {
    let text = format!("#include <utility>\n{F}");
    let end = renamed("swap", &text, "old::f", "swap");
    end.fails("n1", "a written name is no token of the rename", "swap");
}

// Test 6.
#[test]
fn wp948_a_friend_that_a_class_template_declares() {
    let end = f_and("friend", "template <class T> struct W { friend void f(W) {} };\n");
    end.fails("n2", "a declaration in a template", "f");
}

// Test 7.
#[test]
fn wp948_the_new_name_in_another_namespace() {
    let end = f_and("elsewhere", "namespace m { int f2; }\n");
    end.fails("n1", "a written name is no token of the rename", "f2");
}

// Test 8.
const CLASS: &str = "namespace old { struct A { A(); ~A(); int v; }; }\n\
    struct C { operator old::A(); };\nstruct D : old::A { A *p; };\n";

#[test]
fn wp948_a_class_is_a_subject() {
    let end = renamed("class", CLASS, "old::A", "A2");
    assert!(!end.out.has_line("refused "), "{:?}", end.out);
    end.released();
}

#[test]
fn wp948_a_class_is_released() {
    renamed("class-r", CLASS, "old::A", "A2").released();
}

// Test 9.
#[test]
fn wp948_a_name_that_a_macro_pastes() {
    let end = f_and("paste", "#define CAT(a, b) a##b\nnamespace m { int CAT(f, 2); }\n");
    end.fails("n1", "a written name is no token of the rename", "f2");
}

#[test]
fn wp948_a_macro_of_the_new_name_is_refused_as_before() {
    let text = format!("int g(int);\n#define f2 g\n{F}");
    let end = renamed("macro", &text, "old::f", "f2");
    assert!(!end.out.has_line("state verified"), "{:?}", end.out);
    assert!(!end.written);
}

#[test]
fn wp948_a_directive_that_asks_for_the_new_name() {
    let end = f_and("ifdef", "#ifdef f2\n#endif\n");
    end.fails("records", "a directive names it", "f2");
}

/// The reader stays refused, and the report has the place.
#[test]
fn wp948_a_macro_that_makes_a_string_of_the_name() {
    let end = f_and(
        "string",
        "#define CHECK(x) check(x, #x)\nint check(int, const char *);\n\
                               int y = CHECK(f(old::S{}));\n",
    );
    assert!(end.out.has_line("state not_verified"), "{:?}", end.out);
    assert!(!end.written);
    let why = "a macro makes a string of the name";
    assert_eq!(end.condition("records"), ["fails", why, "f2"], "{:?}", end.out);
    let place = "src/a.cpp:7:15\n";
    let line = end.out.stdout.lines().find(|l| l.contains(why)).unwrap_or_default();
    assert!(format!("{line}\n").ends_with(place), "{line}");
}

/// The header's name has the letters of the new name, and is no use of it.
#[test]
fn wp948_a_quoted_header_name_that_has_the_letters_is_no_directive_name() {
    for (name, include, header, to) in [
        ("quoted", "\"sz.h\"", "src/sz.h", "sz"),
        ("angled", "<sz.h>", "src/sz.h", "sz"),
        ("directory", "\"llvm/Error.h\"", "src/llvm/Error.h", "Error"),
    ] {
        let text = format!("#include {include}\n{F}");
        let end = renamed_with(name, &text, ("old::f", to), " -Isrc", &[header]);
        end.released();
    }
}

#[test]
fn wp948_a_pragma_that_saves_a_macro_of_the_new_name() {
    let text = "#pragma push_macro(\"saved\")\n\
                namespace old { struct S {}; int first(S); }\nint x = first(old::S{});\n";
    let end = renamed("push", text, "old::first", "saved");
    end.fails("records", "a directive names it", "saved");
}

/// `HOOK(t)` is the dependent call `f(t)`, written in no file.
#[test]
fn wp948_a_dependent_call_through_a_macro_of_the_command_line() {
    let text = format!(
        "int f(...) {{ return 0; }}\n{F}template <class T> int g(T t) {{ return HOOK(t); }}\n"
    );
    let end = renamed_with("hook", &text, ("old::f", "f2"), " -DHOOK=f", &[]);
    end.fails("n2", "a dependent name", "f");
}

/// `<cstdio>` has macros with a parameter `name`.
#[test]
fn wp948_a_parameter_of_a_library_macro_with_the_new_name() {
    for to in ["name", "alias"] {
        let text = format!("#include <cstdio>\n{F}");
        let end = renamed(&format!("parameter-{to}"), &text, "old::f", to);
        assert_eq!(end.condition("records")[0], "holds", "{:?}", end.out);
    }
}

/// The text names the conditions only of a reader that they could decide.
#[test]
fn wp948_the_text_is_silent_about_a_reader_that_something_else_refuses() {
    let told = f_and("told", "namespace m { int f2; }\n");
    assert!(told.out.stdout.contains("fresh_name"));
    let end = f_and(
        "silent",
        "template <class T> struct W { using X = decltype(f(T())); };\n\
         template <class T> concept C = requires { sizeof(W<T>); };\n\
         static_assert(C<old::S>);\n",
    );
    assert_eq!(end.count("keys"), 0);
    assert!(!end.out.stdout.contains("fresh_name"), "{:?}", end.out);
}

// Test 10.
const UNREAD: [(&str, &str, &str); 3] = [
    ("group", "// f2\n#if 0\nint f2;\n#endif\n", "skipped_group"),
    ("body", "#define NEVER f2\n", "unexpanded_body"),
    ("dropped", "#define NONE(x)\nNONE(f2)\n", "dropped_argument"),
];

/// Counted, and no reason to refuse.
#[test]
fn wp948_a_name_that_no_parser_receives_is_counted() {
    for (name, more, count) in UNREAD {
        let text = format!("{F}{more}").replace("f(", "a_name(").replace("f2", "b_name");
        let end = renamed(name, &text, "old::a_name", "b_name");
        end.released();
        assert_eq!(end.count(count), 1, "{name}");
    }
}

#[test]
fn wp948_a_name_that_no_parser_receives_is_released() {
    f_and("group-r", UNREAD[0].1).released();
}
