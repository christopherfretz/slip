//! WP-1113 (`spec/landed/migrate/WP-1113.md`, `spec/migrate.md` §11.8). An owned macro's body
//! names a mover by its full old name, and the macro is used inside the namespace that moves.
//! The name in the body is written with the new root there too, as it is where the macro is
//! used outside, and the comparison of the image decides.
use super::conflict_list::{at, items, what};
use super::conflict_resolutions::file;
use super::wp438_judge::run_to_end;
use super::wp463_ladders::report;
use super::wp571_split::{migrate_limited, migrate_values};
use super::wp636_stays::{same_value, values};
use super::*;

const OPTIONS: [&str; 3] = ["--judged-control", "--outcome-digest", "only"];

const SINK: &str = "#pragma once
namespace legacy { namespace app { namespace trace { struct Sink { int n = 0; static Sink &get() { static Sink s; return s; } bool on() const { return true; } Sink &put(int v) { n += v; return *this; } }; } } }
";
const QUOTES: &str = "#pragma once
namespace legacy { namespace app { namespace quotes { struct Base { using Result = int; }; } } }
";
/// The macro is used inside the namespace that moves.
const INSIDE: &str = "#include \"trace.h\"
namespace legacy { namespace app { inline int run() { TRACE(3); return trace::Sink::get().n; } } }
int main() { return legacy::app::run() - 3; }
";
const OUTSIDE: &str = "#include \"trace.h\"
int main() { TRACE(3); return legacy::app::trace::Sink::get().n - 3; }
";
const HOLDER: &str = "#pragma once
namespace legacy { namespace app { namespace quotes { namespace internal { template <typename G> struct Holder { using Func = int; }; } } } }
";
const GETTER: &str = "#define DECL_GETTER(P) \\
namespace internal { struct Get##P {}; } \\
extern const ::legacy::app::quotes::internal::Holder< \\
::legacy::app::quotes::internal::Get##P>::Func value##P
";
const GETTER_INSIDE: &str = "#include \"trace.h\"
namespace legacy { namespace app { namespace quotes { DECL_GETTER(A); } } }
const int legacy::app::quotes::valueA = 0;
int main() { return legacy::app::quotes::valueA; }
";
const HANDLERS_INSIDE: &str = "#include \"trace.h\"
namespace legacy { namespace app { namespace quotes { DEFINE_HANDLERS(A) } } }
int main() { return legacy::app::quotes::handleA() - 1; }
";
const HANDLERS_OUTSIDE: &str = "#include \"trace.h\"
DEFINE_HANDLERS(A)
int main() { return handleA() - 1; }
";

/// The bodies of `TRACE(v)`, each with its tag.
const BODIES: [(&str, &str); 5] = [
    (
        "p1",
        "#define TRACE(v) if (legacy::app::trace::Sink::get().on()) \\
legacy::app::trace::Sink::get().put(v)
",
    ),
    (
        "p2",
        "#define TRACE(v) \\
if (true) \\
legacy::app::trace::Sink::get().put(v)
",
    ),
    ("p3", "#define TRACE(v) if (true) legacy::app::trace::Sink::get().put(v)\n"),
    (
        "p4",
        "#define TRACE(v) \\
if (true) \\
    legacy::app::trace::Sink::get().put(v)
",
    ),
    (
        "p5",
        "#define TRACE(v) \\
if (true) \\
(void)legacy::app::trace::Sink::get().put(v)
",
    ),
];
const HANDLERS: &str = "#define DEFINE_HANDLERS(P) \\
legacy::app::quotes::Base::Result handle##P() { return 1; }
";

fn judgments(summary: &Value) -> u64 {
    get_u64(report(summary).get("judged_control").unwrap(), "judgments").unwrap()
}

/// The program is published at the first judgment and everything moves. Its value is 0 before
/// and after with each compiler. In the header only the namespace and the body change: each
/// full old name in `body` is written rooted, also one that was rooted, and nothing else.
fn published(tag: &str, head: &str, body: &str, main: &str) {
    let tag = format!("wp1113-{tag}");
    let header = format!("{head}{body}");
    let files = [("trace.h", header.as_str())];
    let run = migrate_limited("3", &["-std=c++23"], &tag, main, &files, "", &OPTIONS);
    assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
    assert_eq!(judgments(&run.summary), 1, "{tag}: {:?}", run.summary);
    assert!(run.side("stayers").is_empty(), "{tag}: {:?}", run.summary);
    let of_header = run.patch.split("--- ").find(|part| part.starts_with("trace.h\n")).unwrap();
    let lines = |mark: char| -> Vec<&str> {
        let lines = of_header.lines().skip(2).filter_map(|line| line.strip_prefix(mark));
        lines.filter(|line| !line.starts_with("namespace ")).collect()
    };
    let old: Vec<_> = body.lines().filter(|line| line.contains("legacy::")).collect();
    let rooted =
        |line: &&str| line.replace("::legacy::", "legacy::").replace("legacy::", "::acme::");
    let new: Vec<_> = old.iter().map(rooted).collect();
    assert_eq!((lines('-'), lines('+')), (old, new.iter().map(String::as_str).collect()), "{tag}");
    same_value("c++23", &run.root, &run.summary, 0);
}

/// P1 to P5: a statement whose name does not start the body.
#[test]
fn wp1113_a_statement_used_inside_is_written() {
    for (tag, body) in BODIES {
        published(tag, SINK, body, INSIDE);
    }
}

/// P6: the return type of a function. Its pasted name is not touched.
#[test]
fn wp1113_a_declaration_used_inside_is_written() {
    published("p6", QUOTES, HANDLERS, HANDLERS_INSIDE);
}

/// P7: two rooted names in a declaration. The last component of one is pasted and is not
/// touched.
#[test]
fn wp1113_a_rooted_name_with_a_pasted_end_is_written() {
    published("p7", HOLDER, GETTER, GETTER_INSIDE);
}

/// K1 and K2, as before: the name starts the body, or stands in the condition alone.
#[test]
fn wp1113_a_name_that_was_written_inside_still_is() {
    published("k1", SINK, "#define TRACE(v) legacy::app::trace::Sink::get().put(v)\n", INSIDE);
    let main = INSIDE.replace("run() - 3", "run()");
    let body = "#define TRACE(v) if (legacy::app::trace::Sink::get().on()) \\\n(void)0\n";
    published("k2", SINK, body, &main);
}

/// K3, as before: the same bodies, used outside the namespace.
#[test]
fn wp1113_the_same_bodies_used_outside_are_written() {
    for (tag, body) in BODIES {
        published(&format!("k3-{tag}"), SINK, body, OUTSIDE);
    }
    published("k3-p6", QUOTES, HANDLERS, HANDLERS_OUTSIDE);
}

/// The reader of the controls: the macro is used inside the namespace that moves.
const READER: &str = "#include \"trace.h\"
namespace legacy { namespace app { inline int run() { int n = 1; TRACE(3); return n; } } }
int main() { return legacy::app::run(); }
";
const PUT: &str = "#define TRACE(v) if (true) legacy::app::trace::put(n, v)\n";
const MOVED: &str = "namespace legacy { namespace app { namespace trace { \
inline void put(int &n, int) { n = 0; } } } }\n";

/// What an item says, and the place it names.
type Item = ([&'static str; 3], &'static str, u64);

/// Nothing is published, after one judgment. The list is exactly `want`, and the program
/// that was not changed has the value 0.
fn refused(tag: &str, header: &str, main: &str, want: &[Item]) -> Value {
    refused_files(tag, &[("trace.h", header)], main, want)
}

/// [`refused`], with more files than the header.
fn refused_files(tag: &str, files: &[(&str, &str)], main: &str, want: &[Item]) -> Value {
    refused_with(tag, files, main, "", want)
}

/// [`refused_files`], with a policy.
fn refused_with(
    tag: &str,
    files: &[(&str, &str)],
    main: &str,
    policy: &str,
    want: &[Item],
) -> Value {
    let root = test_root(&format!("wp1113-{tag}"));
    let out = root.join("rounds");
    let options = [&OPTIONS[..], &["--rounds-dir", out.to_str().unwrap()]].concat();
    let (code, said, summary) =
        run_to_end(&root, "3", main, policy, files, (&options, "c++23"), |_| {});
    assert_eq!((code, get_str(&summary, "stop_reason")), (1, Some("conflicts")), "{tag}: {said}");
    assert!(!root.join("final.patch").exists(), "{tag}: {said}");
    let list = json::parse(file(&root, "conflicts.json").as_bytes()).unwrap();
    let of = |item| {
        let ([class, kind, label, _], (file, line, _)) = (what(item), at(item));
        ([class, kind, label], file, line)
    };
    let listed: Vec<_> = items(&list).iter().map(of).collect();
    assert_eq!(listed, want, "{tag}: {list:?}");
    same_value("c++23", &root, &summary, 0);
    list
}

/// Control, a wrong image. A function that is already in the destination is the better match
/// for the rooted name, and the value would be 5.
#[test]
fn wp1113_a_name_that_finds_a_resident_is_refused() {
    let resident = MOVED.replace("legacy", "acme").replace("n = 0", "n = 5");
    let moved = MOVED.replace(", int)", ", long)");
    let header = format!("#pragma once\n{resident}{moved}{PUT}");
    let want = [
        (["collision/binding", "denotes_other", "conflict"], "trace.h", 4),
        (["proof", "digest_different", "gap"], "m.cpp", 2),
    ];
    refused("resident", &header, READER, &want);
}

/// Control, a wrong image that only the comparison shows. The name is written and finds its
/// function, and the function reads its own name: the value would be 5.
#[test]
fn wp1113_a_written_name_with_another_outcome_is_refused() {
    let moved = MOVED.replace("n = 0", "n = __PRETTY_FUNCTION__[5] == 'l' ? 0 : 5");
    let header = format!("#pragma once\n{moved}{PUT}");
    let want = [(["change/name_text", "name_text", "conflict"], "trace.h", 2)];
    refused("outcome", &header, READER, &want);
}

/// A namespace `acme` inside the destination takes a relative name. The name is written
/// rooted, so it does not find it.
#[test]
fn wp1113_a_rooted_name_passes_a_nested_namesake() {
    let nested = "namespace acme { namespace app { namespace acme { namespace app { \
                  namespace trace { inline void put(int &n, int) { n = 5; } } } } } }\n";
    published("nested", &format!("#pragma once\n{nested}{MOVED}"), PUT, READER);
}

/// Control: one use finds the function that moves, the other one that stays. No one text is
/// right for both, and the item names the macro's line.
#[test]
fn wp1113_two_uses_that_need_different_texts_are_refused() {
    let other = format!("namespace other {{ {} }}\n", MOVED.trim_end());
    let header = format!("#pragma once\n{MOVED}{other}{PUT}");
    let main = READER.replace("int main() { return legacy::app::run(); }", "")
        + "namespace other { inline int run() { int n = 1; TRACE(3); return n; } }
int main() { return legacy::app::run() + other::run(); }
";
    let want = [
        (["spelling", "place_read_two_ways", "gap"], "trace.h", 4),
        (["spelling", "sema_undeclared_var_use", "gap"], "trace.h", 4),
    ];
    refused("two-texts", &header, &main, &want);
}

/// A name whose root is pasted is not written, and the run ends with it.
#[test]
fn wp1113_a_pasted_root_is_refused() {
    let body = PUT.replace("legacy", "le##gacy");
    let want = [(["spelling", "sema_undeclared_var_use", "gap"], "m.cpp", 2)];
    refused("pasted", &format!("#pragma once\n{MOVED}{body}"), READER, &want);
}

/// A name that the body also makes a string, or pastes to another token, is not written.
#[test]
fn wp1113_a_name_that_is_also_an_operand_is_refused() {
    let want = [(["spelling", "sema_undeclared_var_use", "gap"], "trace.h", 4)];
    let string = MOVED.replace("int)", "const char *)");
    let body = "#define BOTH(f) f(n, #f)
#define TRACE(v) if (true) BOTH(legacy::app::trace::put)\n";
    refused("string", &format!("#pragma once\n{string}{body}"), READER, &want);
    let pasted = MOVED.replace("legacy", "Xlegacy");
    let body = "#define BOTH(f) { f(n, 3); X##f(n, 3); }
#define TRACE(v) if (true) BOTH(legacy::app::trace::put)\n";
    let want = [(["spelling", "sema_undeclared_var_use", "gap"], "trace.h", 5)];
    refused("paste", &format!("#pragma once\n{MOVED}{pasted}{body}"), READER, &want);
}

/// Two readers, and the body makes the name a string in one of them alone. That reader does not
/// propose the body's edit (§2), the other one does, and the one text serves both. So the
/// string changes, as it does where the macro is used outside (WP-373 §3 (S)): the program
/// prints the new name and returns 1 where it returned 0. The run lists the string.
#[test]
fn wp1113_a_name_made_a_string_in_another_reader_is_written_and_listed() {
    let header = "#pragma once
#include <cstdio>
namespace legacy { namespace app { namespace trace { \
inline void put(int &n, const char *s) { std::printf(\"%s;\", s); n = s[0] == ':'; } } } }
#ifdef K
#define BOTH(f) f(n, #f)
#else
#define BOTH(f) f(n, \"-\")
#endif
#define TRACE(v) if (true) BOTH(legacy::app::trace::put)
";
    let other = "#define K
#include \"trace.h\"
namespace legacy { namespace app { int other() { int n = 1; TRACE(3); return n; } } }
";
    let main = READER
        .replace("int main()", "namespace legacy { namespace app { int other(); } }\nint main()")
        .replace(
            "return legacy::app::run();",
            "int n = legacy::app::run(); return n + legacy::app::other();",
        );
    let files = [("trace.h", header), ("k.cpp", other)];
    for digest in ["only", "first"] {
        let options = ["--judged-control", "--outcome-digest", digest];
        let tag = format!("wp1113-string-in-another-{digest}");
        let (run, printed) = migrate_values("c++23", &tag, &main, &files, "", &options, None);
        assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
        assert_eq!(judgments(&run.summary), 1, "{tag}: {:?}", run.summary);
        let body = "-#define TRACE(v) if (true) BOTH(legacy::app::trace::put)
+#define TRACE(v) if (true) BOTH(::acme::app::trace::put)\n";
        assert!(run.patch.contains(body), "{tag}: {}", run.patch);
        let want = [(0, "-;legacy::app::trace::put;"), (1, "-;::acme::app::trace::put;")];
        assert_eq!(printed, want.map(|(code, text)| (code, text.to_owned())), "{tag}");
        values("c++23", &run.root, &run.summary, [0, 1]);
        let told = get_field(&run.summary, "accepted_spelled_text").unwrap();
        let counts = ["readers", "rows"].map(|key| get_u64(told, key).unwrap());
        let [row] = get_field(told, "items").and_then(Value::as_array).unwrap() else {
            panic!("{tag}: {told:?}")
        };
        let [name, file, reader] = ["name", "file", "reader"].map(|key| get_str(row, key).unwrap());
        assert_eq!((counts, name), ([1, 1], "legacy::app::other()"), "{tag}: {told:?}");
        assert!(file.ends_with("/k.cpp") && reader.ends_with("/k.cpp"), "{tag}: {told:?}");
    }
}

/// A relative name that the body makes a string. The use in `legacy` stays and needs the rooted
/// name, the use in `other` needs the text as it is. The first is refused for the string, so it
/// tells no text that it needs, and the list has no clash of two texts beside the parse error:
/// with both uses in one reader, and with one in each of two.
#[test]
fn wp1113_a_relative_name_that_is_made_a_string_tells_no_text() {
    let string = MOVED.replace("int)", "const char *)");
    let other = "namespace other { namespace trace { inline void put(int &n, const char *) { n = 0; } } }\n";
    let header = format!(
        "#pragma once\n{string}{other}#define BOTH(f) f(n, #f)
#define TRACE(v) if (true) BOTH(trace::put)\n"
    );
    let inside = READER.replace("int main() { return legacy::app::run(); }\n", "");
    let stays = "namespace other { int run() { int n = 1; TRACE(3); return n; } }\n";
    let end = "int main() { return legacy::app::run() + other::run(); }\n";
    let want = [(["spelling", "sema_undeclared_var_use", "gap"], "trace.h", 5)];
    let stay = "stay legacy::app::run";
    let one = format!("{inside}{stays}{end}");
    refused_with("relative-one", &[("trace.h", &header)], &one, stay, &want);
    let second = format!("#include \"trace.h\"\n{stays}");
    let files = [("trace.h", header.as_str()), ("k.cpp", second.as_str())];
    let two = format!("{inside}namespace other {{ int run(); }}\n{end}");
    refused_with("relative-two", &files, &two, stay, &want);
}

/// A macro with the name of the new root: the written name would not be the name that is
/// read, so it is not written.
#[test]
fn wp1113_a_macro_named_as_the_new_root_is_refused() {
    let want = [(["spelling", "sema_undeclared_var_use", "gap"], "trace.h", 4)];
    let header = format!("#pragma once\n{MOVED}#define acme other\n{PUT}");
    refused("root-macro", &header, READER, &want);
}

/// Control, a wrong image in one reader of two. In `m.cpp` the destination has no such
/// namespace, so the rooted name is proposed although the lookup is refused. In `k.cpp` a
/// function of the destination is the better match for the same text, and its value would be 5.
#[test]
fn wp1113_a_name_that_finds_a_resident_in_another_reader_is_refused() {
    let moved = MOVED.replace(", int)", ", long)");
    let header = format!("#pragma once\n{moved}{PUT}");
    let resident = MOVED.replace("legacy", "acme").replace("n = 0", "n = 5");
    let other = format!(
        "#include \"trace.h\"\n{resident}namespace legacy {{ namespace app {{ \
         int other() {{ int n = 1; TRACE(3); return n; }} }} }}\n"
    );
    let main = READER
        .replace("int main()", "namespace legacy { namespace app { int other(); } }\nint main()")
        .replace("legacy::app::run();", "legacy::app::run() + legacy::app::other();");
    let files = [("trace.h", header.as_str()), ("k.cpp", other.as_str())];
    let want = [
        (["collision/binding", "denotes_other", "conflict"], "trace.h", 3),
        (["proof", "digest_different", "gap"], "k.cpp", 3),
    ];
    refused_files("two-readers", &files, &main, &want);
}

const MAKERS: &str = "#pragma once
struct Base { int v; };
template <class T> struct Box { int v; };
namespace legacy { namespace app { \
template <class T> struct Held { static int n() { return 3; } }; struct Kind {}; \
inline int n = 3; Base make(); Box<int> box(); } }
";

/// The rooted name directly after `<`, after a splice behind `<`, and after an operator `>`
/// reads as before, and is published.
#[test]
fn wp1113_a_rooted_name_after_a_bracket_is_written() {
    let main = "#include \"trace.h\"
namespace legacy { namespace app { inline int run() { return GET; } } }
int main() { return legacy::app::run() - 3; }
";
    let get = [
        ("less", "#define GET Held<legacy::app::Kind>::n()\n"),
        ("less-splice", "#define GET Held<\\\nlegacy::app::Kind>::n()\n"),
        ("greater", "#define GET 3+(4>legacy::app::n)-1\n"),
    ];
    for (tag, body) in get {
        published(tag, MAKERS, body, main);
    }
}

/// The rooted name after a class: `Base ::acme::app::Kind` is read as a member of `Base`. The
/// image does not parse and nothing is published, with and without a splice before the name.
#[test]
fn wp1113_a_rooted_name_that_joins_the_class_before_it_is_refused() {
    let main = "#include \"trace.h\"
namespace legacy { namespace app { DEFINE } }
int main() { return legacy::app::at != nullptr; }
";
    for (tag, class, line) in
        [("member", "Base ", 5), ("member-splice", "Base \\\n", 6), ("angle", "Box<int>\\\n", 6)]
    {
        let body = format!("#define DEFINE inline {class}legacy::app::Kind::*at = nullptr;\n");
        let want = [(["spelling", "sema_no_member", "gap"], "trace.h", line)];
        refused(tag, &format!("{MAKERS}{body}"), main, &want);
    }
}
