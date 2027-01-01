//! WP-1073 (`spec/landed/migrate/WP-1073.md`): a qualified name directly after a line splice
//! (a backslash and a newline), with no blank between them. The front end's written range starts
//! at the name (`docs/requests/KL2-token-start-after-a-splice.md`), so the place is a site.
use super::conflict_list::{at, entities, items, records, what};
use super::emitted_images::{Compiler, Ran, gccs};
use super::equal_undecided::{Case, moved};
use super::wp463_ladders::rows;
use super::*;

const OPTIONS: [&str; 5] =
    ["--judged-control", "--outcome-digest", "only", "--rounds-dir", "ROOT/rounds"];
const STANDARD: &str = "gnu++23";
const SINK: &str = "#pragma once
namespace legacy { namespace app { namespace trace {
struct Sink {
    static Sink& the() { static Sink s; return s; }
    bool live() const { return true; }
    int out() const { return 3; }
    int put(int v) const { return v; }
};
} } }
";
const MAIN: &str = "#include \"t.h\"\nint main() { TRACE_OUT; return 4; }\n";

/// `define` follows the class in the owned header `t.h`.
fn case(tag: &str, define: &str, main: &str, more: &[(&'static str, &str)]) -> Case {
    let header = format!("{SINK}{define}");
    let files = [&[("t.h", &*header), ("m.cpp", main)], more].concat();
    Case::new(&format!("wp1073-{tag}"), &files)
}

fn each(case: &Case, check: impl Fn(&Compiler, i32, &str, &Ran)) {
    for compiler in gccs("a name after a line splice") {
        let (code, out, ran) = case.run_beside(&compiler, STANDARD, &OPTIONS, "\"-c\"", &[]);
        check(&compiler, code, &out, &ran);
    }
}

/// Exit 0, the patch adds each of `lines`, and the source and the image compile and return
/// `value`.
fn published(case: &Case, lines: &[&str], value: i32) {
    each(case, |compiler, code, out, ran| {
        assert_eq!(code, 0, "{}: {out}", ran.at);
        moved(ran, compiler, STANDARD, [value; 2]);
        for line in lines {
            let line = format!("+{line}");
            assert!(ran.patch.lines().any(|l| l == line), "{}: {line}: {}", ran.at, ran.patch);
        }
    });
}

/// Exit 0, the published files are `files`, byte for byte, and the source and the image compile
/// and return `value`.
fn published_as(case: &Case, files: &[(&str, &str)], value: i32) {
    each(case, |compiler, code, out, ran| {
        assert_eq!(code, 0, "{}: {out}", ran.at);
        let [_, image] = moved(ran, compiler, STANDARD, [value; 2]);
        for (file, text) in files {
            assert_eq!(fs::read_to_string(image.join(file)).unwrap(), *text, "{}: {file}", ran.at);
        }
    });
}

/// Exit 1, no patch, and the one item of the list: class, kind, and its file, line and column.
fn listed(case: &Case, want: [&str; 2], place: (&str, u64, u64)) {
    listed_with(case, want, place, &[]);
}

/// [`listed`], and what verify's records find in the item of the digest: kind and place
/// (WP-1084).
fn listed_with(
    case: &Case,
    want: [&str; 2],
    place: (&str, u64, u64),
    found: &[(&str, (&str, u64, u64))],
) {
    each(case, |_, code, out, ran| {
        assert_eq!((code, &*ran.patch), (1, ""), "{}: {out}", ran.at);
        assert_eq!(get_str(&ran.summary, "stop_reason"), Some("conflicts"), "{}", ran.at);
        let list = fs::read(ran.root.join("rounds/conflicts.json")).unwrap();
        let list = json::parse(&list).unwrap();
        let [item] = items(&list) else { panic!("{}: {list:?}", ran.at) };
        assert_eq!((&what(item)[..2], at(item)), (&want[..], place), "{}: {item:?}", ran.at);
        let records = records(item).iter().map(|of| (get_str(of, "kind").unwrap(), at(of)));
        assert_eq!(records.collect::<Vec<_>>(), found, "{}: {item:?}", ran.at);
    });
}

/// Program a: the macro of three lines.
const TWO_NAMES: &str = "#define TRACE_OUT \\
if (legacy::app::trace::Sink::the().live()) \\
legacy::app::trace::Sink::the().out()
";
const UNDECLARED: [&str; 2] = ["spelling", "sema_undeclared_var_use"];

/// Program a, the whole tree: the two names of the macro have their new path, the opening is
/// moved, and no other byte changes. So each line splice stays where it was.
#[test]
fn wp1073_an_edit_after_a_splice_changes_no_other_byte() {
    let case = case("whole", TWO_NAMES, MAIN, &[]);
    let want = format!("{SINK}{}", TWO_NAMES.replace("legacy::", "::acme::"))
        .replace("namespace legacy ", "namespace acme ");
    published_as(&case, &[("t.h", &*want), ("m.cpp", MAIN)], 4);
}

/// Program a: both names of the `#define` are respelled.
#[test]
fn wp1073_a_name_after_a_splice_in_a_macro_body_is_edited() {
    let lines =
        ["if (::acme::app::trace::Sink::the().live()) \\", "::acme::app::trace::Sink::the().out()"];
    published(&case("body", TWO_NAMES, MAIN, &[]), &lines, 4);
}

/// Program b: the name is the first token of the body.
#[test]
fn wp1073_a_name_that_starts_the_body_after_a_splice_is_edited() {
    let define = "#define TRACE_OUT \\\nlegacy::app::trace::Sink::the().out()\n";
    published(&case("first", define, MAIN, &[]), &["::acme::app::trace::Sink::the().out()"], 4);
}

/// Program c: two names, each directly after a splice.
#[test]
fn wp1073_two_names_after_two_splices_are_edited() {
    let define = "#define TRACE_OUT \\\nlegacy::app::trace::Sink::the().live(); \\
legacy::app::trace::Sink::the().out()\n";
    let lines =
        ["::acme::app::trace::Sink::the().live(); \\", "::acme::app::trace::Sink::the().out()"];
    published(&case("two", define, MAIN, &[]), &lines, 4);
}

/// Program d: a function-like macro uses its parameter after the name.
#[test]
fn wp1073_a_name_after_a_splice_before_a_parameter_is_edited() {
    let define = "#define TRACE_PUT(v) \\\nlegacy::app::trace::Sink::the().put(v)\n";
    let main = "#include \"t.h\"\nint main() { return TRACE_PUT(5); }\n";
    let lines = ["::acme::app::trace::Sink::the().put(v)"];
    published(&case("parameter", define, main, &[]), &lines, 5);
}

/// The other forms of the place: two splices in a row, one that ends in CR LF, one with a blank
/// after its backslash, and one before a leading `::`.
#[test]
fn wp1073_the_other_splices_before_a_name_are_edited() {
    const OUT: &str = "::acme::app::trace::Sink::the().out()";
    let mut failed = Vec::new();
    for (tag, before) in [
        ("twice", "\\\n\\\nlegacy::"),
        ("cr", "\\\r\nlegacy::"),
        ("blank", "\\ \nlegacy::"),
        ("rooted", "\\\n::legacy::"),
    ] {
        let define = format!("#define TRACE_OUT {before}app::trace::Sink::the().out()\n");
        let run = || published(&case(tag, &define, MAIN, &[]), &[OUT], 4);
        if std::panic::catch_unwind(run).is_err() {
            failed.push(tag);
        }
    }
    assert!(failed.is_empty(), "each form has its own message above: {failed:?}");
}

/// The name in the argument of a macro.
#[test]
fn wp1073_a_name_after_a_splice_in_an_argument_is_edited() {
    let main =
        "#include \"t.h\"\nint main() { return ID( \\\nlegacy::app::trace::Sink::the().out()); }\n";
    let line = "acme::app::trace::Sink::the().out()); }";
    published(&case("argument", "#define ID(x) x\n", main, &[]), &[line], 3);
}

/// Program e, a control: with a blank between the splice and the name it is a site.
#[test]
fn wp1073_a_name_after_a_splice_and_a_blank_is_edited() {
    for (tag, blank) in [("space", " "), ("tab", "\t")] {
        let define = TWO_NAMES.replace("\\\nlegacy", &format!("\\\n{blank}legacy"));
        let last = format!("{blank}::acme::app::trace::Sink::the().out()");
        let lines = ["if (::acme::app::trace::Sink::the().live()) \\", &last];
        published(&case(tag, &define, MAIN, &[]), &lines, 4);
    }
}

/// Program f: the macro is in a read-only header. There is no edit in it, and the item is at its
/// first name, which has no splice before it.
#[test]
fn wp1073_a_macro_of_a_read_only_header_is_an_item() {
    let main = MAIN.replace("\"t.h\"", "\"t.h\"\n#include \"dep/m.h\"");
    let more = [("dep/m.h", &*format!("#pragma once\n{TWO_NAMES}"))];
    listed(&case("read-only", "", &main, &more), UNDECLARED, ("m.h", 3, 5));
}

/// Program g: outside a macro. The splice stays, and the name keeps its line.
#[test]
fn wp1073_a_name_after_a_splice_outside_a_macro_is_edited() {
    let main = "#include \"t.h\"\nint f(const \\\nlegacy::app::trace::Sink& s) { return s.out(); }
int main() { return f(legacy::app::trace::Sink::the()); }\n";
    let case = case("file", "", main, &[]);
    published_as(&case, &[("m.cpp", &*main.replace("legacy", "acme"))], 3);
}

/// Program h: a splice inside a name of a macro's body, in a component or between two. The name
/// has no site, no text is written, and the item is at the name.
#[test]
fn wp1073_a_name_that_a_splice_cuts_in_a_macro_body_is_an_item() {
    for (tag, name) in [
        ("cut-root", "lega\\\ncy::app::trace"),
        ("cut-later", "legacy::app::tr\\\nace"),
        ("cut-between", "legacy::\\\napp::trace"),
    ] {
        let define = format!("#define TRACE_OUT {name}::Sink::the().out()\n");
        listed(&case(tag, &define, MAIN, &[]), UNDECLARED, ("t.h", 10, 19));
    }
}

/// Program h outside a macro: the whole name is written anew, without the splice.
#[test]
fn wp1073_a_name_that_a_splice_cuts_outside_a_macro_is_written_whole() {
    let main =
        "#include \"t.h\"\nint main() { return lega\\\ncy::app::trace::Sink::the().out(); }\n";
    let line = "int main() { return acme::app::trace::Sink::the().out(); }";
    published(&case("cut-file", "", main, &[]), &[line], 3);
}

/// The other forms outside a macro, each with its end: the name is published without the
/// splice where the splice is inside a name of a namespace, and is an item otherwise.
#[test]
fn wp1078_a_splice_in_a_qualified_name_outside_a_macro() {
    const FUN: &str = "#pragma once\nnamespace legacy { namespace app { \
                       inline int fun() { return 3; } } }\n";
    let mut failed = Vec::new();
    for (tag, name, edited) in [
        ("in-root", "lega\\\ncy::app::fun", true),
        ("in-middle", "legacy::a\\\npp::fun", true),
        ("in-last", "legacy::app::fu\\\nn", false),
        ("before-colons", "legacy\\\n::app::fun", false),
        ("after-colons", "legacy::\\\napp::fun", false),
        ("after-last-colons", "legacy::app::\\\nfun", false),
        ("after-colons-blank", "legacy::\\\n app::fun", false),
    ] {
        let main = format!("#include \"f.h\"\nint main() {{ return {name}(); }}\n");
        let files = [("f.h", FUN), ("m.cpp", &*main)];
        let case = Case::new(&format!("wp1078-{tag}"), &files);
        let run = || {
            if edited {
                published(&case, &["int main() { return acme::app::fun(); }"], 3);
            } else {
                listed(&case, UNDECLARED, ("m.cpp", 2, 21));
            }
        };
        if std::panic::catch_unwind(run).is_err() {
            failed.push(tag);
        }
    }
    assert!(failed.is_empty(), "each form has its own message above: {failed:?}");
}

/// The splice is behind a leading `::`, outside a macro. The name was published with the two
/// lines joined before WP-1078. Now it is not edited: an item at the first name.
#[test]
fn gap_wp1078_a_name_after_a_leading_separator_and_a_splice() {
    let header = "#pragma once\nnamespace legacy { namespace app { \
                  inline int fun() { return 3; } } }\n";
    let main = "#include \"f.h\"\nint main() { return ::\\\nlegacy::app::fun(); }\n";
    let case = Case::new("wp1078-rooted-file", &[("f.h", header), ("m.cpp", main)]);
    listed(&case, ["spelling", "sema_no_member"], ("m.cpp", 2, 23));
}

/// A later `__LINE__` of `main`: the splice before a name stays, so the line is the same and the
/// unit is published. A name that a splice cuts is written whole, the line is another one, and
/// the unit is an item of the digest, at `main`. The records find the change at the `__LINE__`.
#[test]
fn wp1078_a_later_line_number_is_kept_where_the_splice_is_before_the_name() {
    let main = |name: &str| {
        format!(
            "#include \"t.h\"\nint main() {{ int a = {name}::app::trace::Sink::the().out();
  return a + __LINE__; }}\n"
        )
    };
    let kept = case("line-kept", "", &main("\\\nlegacy"), &[]);
    published(&kept, &["acme::app::trace::Sink::the().out();"], 7);
    let cut = case("line-cut", "", &main("lega\\\ncy"), &[]);
    let found = [("Changed", ("m.cpp", 4, 14))];
    listed_with(&cut, ["proof", "digest_different"], ("m.cpp", 2, 5), &found);
}

/// In a macro's body `:` stands before the splice. The name would need a leading `::`, and the
/// three colons would be read as `::` and `:`. So it is not edited.
#[test]
fn wp1078_a_rooted_name_does_not_join_the_colon_before_the_splice() {
    let define = "#define PICK(c) c?0:\\\nlegacy::app::trace::Sink::the().out()\n";
    let main = "#include \"t.h\"\nint main(int n, char **) { return PICK(n > 5); }\n";
    listed(&case("joins", define, main, &[]), UNDECLARED, ("t.h", 10, 21));
}

/// The macro is used in the namespace that moves and that its name goes through. The front end
/// gives no certificate for a text with a splice, and none is needed: the name is proposed and
/// the judge decides (WP-1113). A blank after the splice makes no difference.
#[test]
fn wp1078_a_name_after_a_splice_in_a_macro_used_where_it_moves() {
    let main = "#include \"t.h\"\nnamespace legacy { namespace app { int use() { return OUT; } } }
int main() { return legacy::app::use(); }\n";
    let of =
        |before: &str| format!("#define OUT \\\n{before}legacy::app::trace::Sink::the().out()\n");
    // The backslash and the line break stay where they were.
    let t = format!("{SINK}{}", of("")).replace("legacy::", "::acme::");
    let t = t.replace("namespace legacy ", "namespace acme ");
    assert!(t.ends_with("#define OUT \\\n::acme::app::trace::Sink::the().out()\n"), "{t}");
    let m = main.replace("legacy", "acme");
    published_as(&case("inside", &of(""), main, &[]), &[("t.h", &*t), ("m.cpp", &*m)], 3);
    let blank = case("inside-blank", &of(" "), main, &[]);
    published(&blank, &[" ::acme::app::trace::Sink::the().out()"], 3);
}

/// WP-1115: the splice is between two parts of a name in a macro's body. The front end's answer
/// for that gap does not tell a splice from a comment, so the name is refused `comment_in_name`
/// and keeps its text, and the image does not parse. It is the same where the macro is used in
/// the namespace that moves, where a certificate is needed too, and outside it. With the splice
/// behind the name both programs are published.
#[test]
fn gap_wp1115_a_splice_between_the_parts_of_a_name_in_a_macro() {
    let inside =
        "#include \"t.h\"\nnamespace legacy { namespace app { int use() { return OUT; } } }
int main() { return legacy::app::use(); }\n";
    let outside = "#include \"t.h\"\nint main() { return OUT; }\n";
    for (tag, main) in [("inside", inside), ("outside", outside)] {
        let of = |name: &str| format!("#define OUT \\\n  ::legacy::app::trace::{name}.out()\n");
        let cut = case(&format!("cut-{tag}"), &of(" \\\n    Sink::the()"), main, &[]);
        each(&cut, |_, code, out, ran| {
            assert_eq!((code, &*ran.patch), (1, ""), "{}: {out}", ran.at);
            let [unit] = rows(&ran.summary, "units") else { panic!("{}", ran.at) };
            let why: Vec<_> =
                rows(unit, "final_refusal_reasons").iter().filter_map(Value::as_str).collect();
            assert!(why.contains(&"comment_in_name"), "{}: {why:?}", ran.at);
        });
        let whole = case(&format!("whole-{tag}"), &of("Sink::the() \\\n    "), main, &[]);
        let lines = ["  ::acme::app::trace::Sink::the() \\"];
        published(&whole, &lines, 3);
    }
}

/// The name of a namespace's opening after a splice is edited, and the judge refuses the image:
/// it takes the opening for one that is split. With a blank after the splice it is published.
///
/// OWED: the one refused reader has two items, that of the digest and `split`. A split is
/// not a row of the records, so WP-1084 does not make it a `records:` line of the first.
#[test]
fn gap_wp1078_an_opening_whose_name_is_after_a_splice() {
    let of = |before: &str| {
        format!(
            "namespace \\\n{before}legacy {{ int k() {{ return 3; }} }}\nint main() {{ return legacy::k(); }}\n"
        )
    };
    let main = of("");
    let case = Case::new("wp1078-opening", &[("m.cpp", &*main)]);
    each(&case, |_, code, out, ran| {
        assert_eq!((code, &*ran.patch), (1, ""), "{}: {out}", ran.at);
        let list = fs::read(ran.root.join("rounds/conflicts.json")).unwrap();
        let list = json::parse(&list).unwrap();
        let [digest, item] = items(&list) else { panic!("{}: {list:?}", ran.at) };
        assert_eq!(what(digest)[..2], ["proof", "digest_different"], "{}: {digest:?}", ran.at);
        assert_eq!((at(digest), records(digest)), (("m.cpp", 3, 5), &[][..]), "{}", ran.at);
        assert_eq!(what(item)[..2], ["proof", "split"], "{}: {item:?}", ran.at);
        let [subject] = &entities(item)[..] else { panic!("{}: {item:?}", ran.at) };
        assert_eq!(*subject, ["legacy::k()", "subject", "stays"], "{}", ran.at);
    });
    let main = of(" ");
    let case = Case::new("wp1078-opening-blank", &[("m.cpp", &*main)]);
    each(&case, |_, code, out, ran| {
        assert_eq!(code, 0, "{}: {out}", ran.at);
        assert!(ran.patch.contains("\n+ acme { int k() { return 3; } }\n"), "{}", ran.patch);
    });
}
