//! WP-904 (`docs/wp/WP-904.md`, `spec/landed/migrate/WP-904.md`): a qualified name with
//! white space between its components is respelled and keeps the white space, so every token
//! from its last name on stands on the line where it stood. The first program is reduced from
//! real code.
use super::emitted_images::{Compiler, clang, compiled_by, gccs};
use super::one_pass::ONE_PASS;
use super::wp438_judge::run_switched;
use super::wp584_compilers::{code_at, published};
use super::*;

/// Read-only. It keeps the old namespace alive.
const LIB: &str = "#pragma once\nnamespace legacy { namespace vend { struct Key { int k; }; } }\n";

/// A program, what the image has in place of its name, and the value of both.
struct Case {
    name: &'static str,
    source: String,
    site: [&'static str; 2],
    value: i32,
}

/// `Rec`, a use of it with `NAME` in place of its name, and the line of a later token as a
/// part of the value: `b[1]` is 1 where the line is the one of the source.
fn case(name: &'static str, body: &str, site: [&'static str; 2]) -> Case {
    let source = format!(
        "#include \"dep/lib.h\"\n\
         namespace legacy {{ namespace proj {{\nstruct Rec {{ int v; }};\n}} }}\n{}\n",
        body.replace("NAME", site[0])
    );
    // A `\r` alone ends a line too.
    let before = source[..source.find("__LINE__").unwrap()].replace("\r\n", "\n");
    let line = 1 + before.matches(['\n', '\r']).count();
    Case { name, source, site, value: 7 + i32::try_from(line).unwrap() }
}

/// Runs the engine with each compiler in the database and checks that the whole move is
/// published, that the image differs from the source at the name as stated, that no line
/// break is lost or added, and that all compilers give the value for source and image.
fn moves(case: &Case, options: &[&str]) {
    let Case { name, source, site: [before, after], value } = case;
    let compilers: Vec<_> = gccs("a name over a line break").into_iter().chain([clang()]).collect();
    for standard in ["c++17", "c++23"] {
        for database in &compilers {
            let at = format!("name-gaps-{name}-{}-{standard}", database.name);
            let root = test_root(&at);
            let (code, said, summary) = run(&root, source, options, standard, database);
            assert_eq!(code, 0, "{at}: {said}");
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{at}: {said}");
            let file = published(&root);
            let image = fs::read_to_string(&file).unwrap();
            assert!(source.contains(before), "{at}");
            assert!(image.contains(after), "{at}: `{after}`:\n{image}");
            // The text behind the name, and the line where it stands.
            let last = |text: &str, name: &str| {
                let end = text.find(name).unwrap() + name.len();
                text[..end].matches('\n').count()
            };
            assert_eq!(last(&image, after), last(source, before), "{at}:\n{image}");
            assert_eq!(image.lines().count(), source.lines().count(), "{at}:\n{image}");
            for compiler in &compilers {
                for text in [&root.join("src/m.cpp"), &file] {
                    let code = code_at(standard, &root, (compiler.build)(), text);
                    let by = &compiler.name;
                    assert_eq!(code, Some(*value), "{at}: {} by {by}:\n{image}", text.display());
                }
            }
        }
    }
}

fn run(
    root: &Path,
    source: &str,
    options: &[&str],
    standard: &str,
    database: &Compiler,
) -> (i32, String, Value) {
    let files = [("dep/lib.h", LIB)];
    let configure = |db: &Path| compiled_by(db, database.path.to_str().unwrap());
    run_switched(root, "40", source, "", &files, (options, standard), configure, None)
}

/// The cast of the real code. The line of the last token of the initializer is in the value.
const CAST: &str = "namespace legacy { namespace proj {\n\
    struct It { explicit It(char* p) : q(reinterpret_cast<NAME*>(p)), n(__LINE__) {} Rec* q; int n; };\n\
    int use(char* p) { It i(p); return i.q->v + i.n; }\n} }\n\
    int main() { alignas(4) char b[4] = {}; reinterpret_cast<int&>(b) = 7; return legacy::proj::use(b); }";

#[test]
fn wp904_a_name_over_a_line_break_is_respelled_and_keeps_its_line() {
    let site = ["legacy::proj::\n                 Rec", "acme::proj::\n                 Rec"];
    moves(&case("cast", CAST, site), ONE_PASS);
}

/// White space on each side of each `::`. The image has each at its place (WP-929). A
/// `\r` before a `::` and a `\n` behind it stay two line breaks.
#[test]
fn wp904_white_space_at_each_place_of_a_name_stays_there() {
    for (name, site) in [
        ("blank-before", ["legacy ::proj::Rec", "acme ::proj::Rec"]),
        ("blank-after", ["legacy:: proj::Rec", "acme:: proj::Rec"]),
        ("break-before", ["legacy::proj\n  ::Rec", "acme::proj\n  ::Rec"]),
        ("two-breaks", ["legacy::\n proj\n  ::\n\tRec", "acme::\n proj\n  ::\n\tRec"]),
        ("leading", ["::\n legacy::proj::Rec", "::\n acme::proj::Rec"]),
        ("joined-break", ["legacy::proj\r::\nRec", "acme::proj\r::\nRec"]),
        ("crlf", ["legacy::proj::\r\n Rec", "acme::proj::\r\n Rec"]),
    ] {
        moves(&case(name, CAST, site), ONE_PASS);
    }
}

/// The same at a using-declaration, an alias, a base specifier, a macro argument, a class
/// head and a declarator.
#[test]
fn wp904_each_kind_of_name_keeps_its_line() {
    let site = ["legacy::proj::\n  Rec", "acme::proj::\n  Rec"];
    let ends = "int main() { Rec r{7}; return r.v + __LINE__; }";
    let base =
        "struct D : NAME { int n = __LINE__; };\nint main() { D d; d.v = 7; return d.v + d.n; }";
    let argument =
        "#define ID(...) __VA_ARGS__\nint main() { ID(NAME) r{7}; return r.v + __LINE__; }";
    for (name, body) in [
        ("using", format!("using NAME;\n{ends}")),
        ("alias", format!("using Rec = NAME; {ends}")),
        ("base", base.to_owned()),
        ("argument", argument.to_owned()),
    ] {
        moves(&case(name, &body, site), ONE_PASS);
    }
    let body = "namespace legacy { namespace proj { struct In; int f(int); } }\n\
                struct NAME { int v = 7; }; int main() { legacy::proj::In i; return i.v + __LINE__; }";
    let site = ["legacy::proj::\n  In", "acme::proj::\n  In"];
    moves(&case("class-head", body, site), ONE_PASS);
    let body = body.replace("struct NAME { int v = 7; };", "int NAME(int n) { return n; }");
    let body = body.replace("legacy::proj::In i; return i.v", "return legacy::proj::f(7)");
    let site = ["legacy::proj::\n  f", "acme::proj::\n  f"];
    moves(&case("declarator", &body, site), ONE_PASS);
}

/// A name in a replacement list, whole and up to a qualifier. Neither can hold a line break.
#[test]
fn wp904_a_name_in_a_macro_body_keeps_its_white_space() {
    let body = "#define REC NAME\nint main() { REC r{7}; return r.v + __LINE__; }";
    moves(&case("body", body, ["legacy:: proj ::Rec", "acme:: proj ::Rec"]), ONE_PASS);
    let body = "#define MK(T) NAME::T\nint main() { MK(Rec) r{7}; return r.v + __LINE__; }";
    moves(&case("body-head", body, ["legacy ::\tproj", "::acme ::\tproj::T"]), ONE_PASS);
}

/// A `--from` of two components renames the second. A spelling with fewer qualifiers than
/// the name is in `slip_refactor`'s `wp904_every_rung_keeps_the_white_space`.
#[test]
fn wp904_a_root_of_two_components_keeps_the_line() {
    let options = [ONE_PASS, &["--from", "legacy::proj", "--to", "legacy::acme"]].concat();
    let site = ["legacy::\n proj::\n  Rec", "legacy::\n acme::\n  Rec"];
    moves(&case("inner-root", CAST, site), &options);
}

/// Anything else between two components is still refused. The refusal is asserted in
/// `slip_refactor`'s `rq_comment_in_name_refuses`; the same program with a line break alone
/// is published above. The name keeps its text, so the class it names stays (WP-884), and
/// `It`, which has the name in it. The function beside them moves.
#[test]
fn wp904_a_comment_or_a_line_splice_in_a_name_is_still_not_respelled() {
    let _back_out = one_pass::back_out_by_compiler();
    for (name, written) in [
        ("comment", "legacy::proj::/*c*/\n Rec"),
        ("line-comment", "legacy::proj:: // c\n Rec"),
        ("splice", "legacy::proj::\\\n Rec"),
        ("break-and-comment", "legacy::\n proj::/*c*/Rec"),
    ] {
        let case = case(name, CAST, [written, written]);
        moves(&case, ONE_PASS);
        let root = test_root(&format!("name-gaps-{name}-stays"));
        let (_, said, summary) = run(&root, &case.source, ONE_PASS, "c++17", &clang());
        let census = get_field(&summary, "stayer_census").unwrap();
        let rows = get_field(census, "rows").and_then(Value::as_array).unwrap();
        let mut stay: Vec<_> = rows.iter().filter_map(|row| get_str(row, "name")).collect();
        stay.sort_unstable();
        assert_eq!(stay, ["legacy::proj::It", "legacy::proj::Rec"], "{name}: {said}");
        assert_eq!(get_u64(census, "movers"), Some(1), "{name}: {said}");
    }
}

/// A character that is no white space stands directly behind the `::` in a replacement list.
/// Such a macro can only be expanded into a string. Nothing is rewritten there.
#[test]
fn wp904_a_character_that_is_no_white_space_is_not_lost() {
    for (name, character) in [("copyright", '\u{a9}'), ("unicode-space", '\u{2003}')] {
        let define = format!("#define N legacy::proj::{character}Rec\n");
        let source = format!(
            "#include \"dep/lib.h\"\nnamespace legacy {{ namespace proj {{ struct Rec {{ int v; }}; }} }}\n\
             {define}#define TEXT(x) #x\n#define EXPANDED(x) TEXT(x)\n\
             int main() {{ legacy::proj::\n Rec r{{sizeof(EXPANDED(N))}}; return r.v; }}\n"
        );
        let at = format!("name-gaps-{name}");
        let root = test_root(&at);
        let (code, said, summary) = run(&root, &source, ONE_PASS, "c++17", &clang());
        assert_eq!(code, 0, "{at}: {said}");
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{at}: {said}");
        let file = published(&root);
        let image = fs::read_to_string(&file).unwrap();
        assert!(image.contains(&define), "{at}:\n{image}");
        assert!(image.contains("acme::proj::\n Rec r"), "{at}:\n{image}");
        let value = |text: &Path| code_at("c++17", &root, (clang().build)(), text);
        assert_eq!(value(&file), value(&root.join("src/m.cpp")), "{at}:\n{image}");
    }
}

/// A splice directly before a component stands in the gap before it, since a component's
/// range starts at its first byte (WP-1078). So the name is not respelled and keeps its
/// line, and what stays is as with a splice elsewhere in the name. Before, the splice was
/// dropped, and the judge refused the other `__LINE__`.
#[test]
fn wp904_a_splice_before_a_component_keeps_the_name_and_its_line() {
    let _back_out = one_pass::back_out_by_compiler();
    let written = "legacy::\\\nproj::Rec";
    let case = case("splice-before-a-component", CAST, [written, written]);
    moves(&case, ONE_PASS);
    let tree = "#include \"dep/lib.h\"\n\
        namespace legacy { namespace proj {\nstruct Rec { int v; };\n} }\n\
        namespace acme { namespace proj {\n\
        }} namespace legacy { namespace proj { \
        struct It { explicit It(char* p) : q(reinterpret_cast<legacy::\\\nproj::Rec*>(p)), \
        n(__LINE__) {} Rec* q; int n; }; }} namespace acme { namespace proj {\n\
        int use(char* p) { ::legacy::proj::It i(p); return i.q->v + i.n; }\n} }\n\
        int main() { alignas(4) char b[4] = {}; reinterpret_cast<int&>(b) = 7; \
        return acme::proj::use(b); }\n";
    is_published_as(&case, tree);
}

/// A macro argument that starts with a splice and a name with a leading `::` is respelled,
/// as it is without the splice, and the splice stays. Before WP-1078 the front end had no
/// answer for the name (`NoRecord`), and it was refused.
#[test]
fn wp904_a_leading_separator_behind_a_splice_in_an_argument_is_respelled() {
    let body = "#define ID(x) x\nint main() { ID(NAME) r{7}; return r.v + __LINE__; }";
    let site = [":: legacy::proj::Rec", ":: acme::proj::Rec"];
    moves(&case("argument-leading", body, site), ONE_PASS);
    let site = ["\\\n:: legacy::proj::Rec", "\\\n:: acme::proj::Rec"];
    let case = case("argument-splice", body, site);
    moves(&case, ONE_PASS);
    is_published_as(&case, &case.source.replace("legacy", "acme"));
}

/// The whole text of the image.
fn is_published_as(case: &Case, tree: &str) {
    let at = format!("name-gaps-{}-tree", case.name);
    let root = test_root(&at);
    let (code, said, _) = run(&root, &case.source, ONE_PASS, "c++17", &clang());
    assert_eq!(code, 0, "{at}: {said}");
    assert_eq!(fs::read_to_string(published(&root)).unwrap(), tree, "{at}: {said}");
}
