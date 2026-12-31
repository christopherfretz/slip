//! WP-1073 (`spec/landed/migrate/WP-1073.md`): a qualified name directly after a line splice
//! (a backslash and a newline), with no blank between them. The front end's range of the name's
//! first token holds the splice (`docs/requests/KL2-token-start-after-a-splice.md`), so the
//! place is no site, and the tests of the wanted end are ignored until the front end answers.
use super::conflict_list::{at, items, what};
use super::emitted_images::{Compiler, Ran, gccs};
use super::equal_undecided::{Case, moved};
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

/// Exit 1, no patch, and the one item of the list: class, kind, and its file, line and column.
fn listed(case: &Case, want: [&str; 2], place: (&str, u64, u64)) {
    each(case, |_, code, out, ran| {
        assert_eq!((code, &*ran.patch), (1, ""), "{}: {out}", ran.at);
        assert_eq!(get_str(&ran.summary, "stop_reason"), Some("conflicts"), "{}", ran.at);
        let list = fs::read(ran.root.join("rounds/conflicts.json")).unwrap();
        let list = json::parse(&list).unwrap();
        let [item] = items(&list) else { panic!("{}: {list:?}", ran.at) };
        assert_eq!((&what(item)[..2], at(item)), (&want[..], place), "{}: {item:?}", ran.at);
    });
}

/// Program a: the macro of three lines.
const TWO_NAMES: &str = "#define TRACE_OUT \\
if (legacy::app::trace::Sink::the().live()) \\
legacy::app::trace::Sink::the().out()
";
const UNDECLARED: [&str; 2] = ["spelling", "sema_undeclared_var_use"];

/// Program a today: the name after `if (` is edited and the one after the splice is not. That
/// image does not parse, so nothing is published. This test goes when the front end answers.
#[test]
fn wp1073_until_the_front_end_answers_the_name_is_an_item() {
    listed(&case("today", TWO_NAMES, MAIN, &[]), UNDECLARED, ("t.h", 11, 45));
}

/// Program a: both names of the `#define` are respelled.
#[test]
#[ignore = "needs: Kiln, a written range that starts at the name after a line splice (request KL2)"]
fn wp1073_a_name_after_a_splice_in_a_macro_body_is_edited() {
    let lines =
        ["if (::acme::app::trace::Sink::the().live()) \\", "::acme::app::trace::Sink::the().out()"];
    published(&case("body", TWO_NAMES, MAIN, &[]), &lines, 4);
}

/// Program b: the name is the first token of the body.
#[test]
#[ignore = "needs: Kiln, a written range that starts at the name after a line splice (request KL2)"]
fn wp1073_a_name_that_starts_the_body_after_a_splice_is_edited() {
    let define = "#define TRACE_OUT \\\nlegacy::app::trace::Sink::the().out()\n";
    published(&case("first", define, MAIN, &[]), &["::acme::app::trace::Sink::the().out()"], 4);
}

/// Program c: two names, each directly after a splice.
#[test]
#[ignore = "needs: Kiln, a written range that starts at the name after a line splice (request KL2)"]
fn wp1073_two_names_after_two_splices_are_edited() {
    let define = "#define TRACE_OUT \\\nlegacy::app::trace::Sink::the().live(); \\
legacy::app::trace::Sink::the().out()\n";
    let lines =
        ["::acme::app::trace::Sink::the().live(); \\", "::acme::app::trace::Sink::the().out()"];
    published(&case("two", define, MAIN, &[]), &lines, 4);
}

/// Program d: a function-like macro uses its parameter after the name.
#[test]
#[ignore = "needs: Kiln, a written range that starts at the name after a line splice (request KL2)"]
fn wp1073_a_name_after_a_splice_before_a_parameter_is_edited() {
    let define = "#define TRACE_PUT(v) \\\nlegacy::app::trace::Sink::the().put(v)\n";
    let main = "#include \"t.h\"\nint main() { return TRACE_PUT(5); }\n";
    let lines = ["::acme::app::trace::Sink::the().put(v)"];
    published(&case("parameter", define, main, &[]), &lines, 5);
}

/// The other forms of the place: two splices in a row, one that ends in CR LF, one with a blank
/// after its backslash, and one before a leading `::`.
#[test]
#[ignore = "needs: Kiln, a written range that starts at the name after a line splice (request KL2)"]
fn wp1073_the_other_splices_before_a_name_are_edited() {
    for (tag, before) in [
        ("twice", "\\\n\\\nlegacy::"),
        ("cr", "\\\r\nlegacy::"),
        ("blank", "\\ \nlegacy::"),
        ("rooted", "\\\n::legacy::"),
    ] {
        let define = format!("#define TRACE_OUT {before}app::trace::Sink::the().out()\n");
        published(&case(tag, &define, MAIN, &[]), &[], 4);
    }
}

/// The name in the argument of a macro: nothing edits it either.
#[test]
#[ignore = "needs: Kiln, a written range that starts at the name after a line splice (request KL2)"]
fn wp1073_a_name_after_a_splice_in_an_argument_is_edited() {
    let main =
        "#include \"t.h\"\nint main() { return ID( \\\nlegacy::app::trace::Sink::the().out()); }\n";
    published(&case("argument", "#define ID(x) x\n", main, &[]), &[], 3);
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

/// Program g: outside a macro the name is edited. The text of the line end is not asserted: the
/// front end's range holds the splice, so today the edit joins the two lines.
#[test]
fn wp1073_a_name_after_a_splice_outside_a_macro_is_edited() {
    let main = "#include \"t.h\"\nint f(const \\\nlegacy::app::trace::Sink& s) { return s.out(); }
int main() { return f(legacy::app::trace::Sink::the()); }\n";
    let case = case("file", "", main, &[]);
    published(&case, &["int main() { return f(acme::app::trace::Sink::the()); }"], 3);
    each(&case, |_, _, _, ran| {
        assert!(ran.patch.contains("acme::app::trace::Sink& s) {"), "{}", ran.patch);
    });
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
