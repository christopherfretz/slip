//! The limits `spec/landed/migrate/WP-569.md` states: what the one pass and the site
//! ladders make of the programs. Each test pins what the run does today.
use super::wp567_member_qualifier::refused_whole;
use super::wp630_known_base::{both_gcc, migrated_with};
use super::*;

pub(super) const DEP: &str = "#pragma once\nnamespace legacy {\n\
    struct B { static constexpr int k() { return 4; } };\n}\n\
    #define DEPK() B::k()\n";
pub(super) const LAMBDA: &str = "[] { return DEPK(); }()";
const LADDERS: [&str; 3] = ["--site-ladders", "--judge-rounds", "10"];
const ELSEWHERE: &str = "namespace acme { int elsewhere() { return 0; } }";
const THIRD: &str = "namespace acme { int third() { return 0; } }";

/// What a run with site ladders gives: the stop reason, the verdict and the changed lines.
type Given = (String, String, Vec<String>);

/// Why no comparison decides a reader that no edit reaches.
pub(super) const NOT_REACHED: &str = "it reads no file that the image changes";

/// The site ladders, with `more` options.
fn run(tag: &str, files: &[(&str, &str)], more: &[&str]) -> (Given, Value) {
    let mut all = vec![("dep/dep.h", DEP)];
    all.extend(files);
    let is_source = |f: &&str| Path::new(f).extension().is_some_and(|e| e == "cpp");
    let tus: Vec<&str> = files.iter().map(|f| f.0).filter(is_source).collect();
    let tag = format!("wp569-limits-{tag}");
    let options = [&LADDERS[..], more].concat();
    let (patch, report, summary) = wp343_run_image(&tag, &all, &tus, false, &options, &|_, _| ());
    let lines = patch
        .lines()
        .filter(|l| l.starts_with('+') && !l.starts_with("+++"))
        .map(|l| l[1..].to_owned())
        .collect();
    let verdict = get_str(&report, "verdict").unwrap_or("no image").to_owned();
    ((get_str(&summary, "stop_reason").unwrap().to_owned(), verdict, lines), summary)
}

/// `a.cpp`: `setup`, `body` in an opening of `legacy`, and an unrelated function
/// in another opening.
fn source(setup: &str, body: &str) -> String {
    format!(
        "#include \"dep/dep.h\"\n{setup}\n// apart\n// apart\nnamespace legacy {{ {body} }}\n\
         // apart\n// apart\nnamespace legacy {{ int unrelated() {{ return 0; }} }}\n"
    )
}

const OTHER: (&str, &str) = ("b.cpp", "namespace legacy { int elsewhere() { return 0; } }\n");

/// An explicit instantiation whose argument holds the lambda, and a function in
/// another file.
pub(super) fn instantiation() -> [(&'static str, String); 2] {
    let body = format!(
        "template <int N> int f() {{ return N; }} }}\n// apart\n// apart\n\
         namespace legacy {{ template int f<{LAMBDA}>();"
    );
    [("a.cpp", source("", &body)), (OTHER.0, OTHER.1.to_owned())]
}

/// `value` in a `static_assert` of a header that two files include, and a file
/// that does not include it.
pub(super) fn header_with(value: &str) -> [(&'static str, String); 4] {
    let own = format!(
        "#pragma once\n#include \"dep/dep.h\"\n\
         namespace legacy {{ static_assert({value} == 4); }}\n"
    );
    let unit = |name| format!("namespace legacy {{ int {name}() {{ return 0; }} }}\n");
    let with = |name| format!("#include \"own.h\"\n{}", unit(name));
    [
        ("own.h", own),
        ("a.cpp", with("unrelated")),
        ("b.cpp", with("elsewhere")),
        ("c.cpp", unit("third")),
    ]
}

/// The files as the runs here take them.
fn texts<'a>(files: &'a [(&'static str, String)]) -> Vec<(&'a str, &'a str)> {
    files.iter().map(|(path, text)| (*path, text.as_str())).collect()
}

/// The causes for which the one pass refuses [`source`] beside another translation unit,
/// at the C++ standard `standard`. It writes nothing.
fn refused(standard: &str, tag: &str, setup: &str, body: &str) -> Vec<String> {
    let files = [("a.cpp", &*source(setup, body)), OTHER, ("dep/dep.h", DEP)];
    refused_whole(&format!("wp569-limits-{tag}"), standard, &files, &[], None)
}

/// The cause at the name in the body of [`DEP`]'s macro `DEPK`, which no edit can write.
const NAME: &str = "sema_undeclared_var_use dep/dep.h:5";

fn gives(stop: &str, verdict: &str, lines: &[&str]) -> Given {
    (stop.to_owned(), verdict.to_owned(), lines.iter().map(|l| (*l).to_owned()).collect())
}

/// In the site ladders nothing is published, and the readers verify does not
/// accept are those of `unaccepted`. Only undecided rows that are equal in both
/// images speak against each, and `detail` says why the comparison does not decide them
/// (WP-794).
fn withheld(
    tag: &str,
    files: &[(&str, &str)],
    options: &[&str],
    detail: Option<&str>,
    unaccepted: &[&str],
) {
    let (given, summary) = run(tag, files, options);
    assert_eq!(given, gives("reader_not_accepted", "no image", &[]), "{tag}");
    let listed = get_field(&summary, "not_accepted").unwrap();
    let Some(Value::Array(readers)) = get_field(listed, "readers") else {
        panic!("{tag}: {listed:?}");
    };
    let mut names = Vec::new();
    for reader in readers {
        let main = Path::new(get_str(reader, "main").unwrap());
        names.push(main.file_name().unwrap().to_str().unwrap());
        assert_eq!(get_str(reader, "state"), Some("mismatch"), "{tag}: {reader:?}");
        let reason = get_field(reader, "reason").unwrap();
        // On the records alone the row itself is the reason.
        let (why, kind) = match detail {
            Some(_) => ("undecided", None),
            None => ("finding", Some("derived_indeterminate")),
        };
        assert_eq!(get_str(reason, "reason"), Some(why), "{tag}: {reader:?}");
        assert_eq!(get_str(reason, "detail"), detail, "{tag}: {reader:?}");
        if kind.is_some() {
            assert_eq!(get_str(reason, "kind"), kind, "{tag}: {reader:?}");
        }
    }
    assert_eq!(names, unaccepted, "{tag}");
}

/// In the site ladders a name in a class head keeps the class, and the rest of its
/// file stays too.
#[test]
fn wp569_a_name_in_a_class_head_keeps_its_whole_file_in_the_ladders() {
    let body = "struct alignas(DEPK()) A { int v; };";
    let (given, _) = run("head-ladders", &[("a.cpp", &source("", body)), OTHER], &[]);
    assert_eq!(given, gives("refusal_free", "verified", &[ELSEWHERE]));
}

/// In the site ladders an explicit instantiation of a function whose argument
/// holds the lambda withholds the whole run, also the function of the other
/// file. Verify does not account for this lambda (`unsupported
/// local/closure-owner`, equal before and after), and a ladder run publishes
/// only what verify accepts for every reader (WP-571). Before that rule it
/// published a right image with both functions moved, as `not_verified`.
/// That is so with `--records-only`: otherwise the comparison decides the
/// row (`closed_world_limits.rs`). WP-643 is to let verify read the unit.
#[test]
fn wp569_ladder_limit_the_file_of_an_explicitly_instantiated_function() {
    let files = instantiation();
    withheld("instantiation", &texts(&files), &["--records-only"], None, &["a.cpp"]);
}

/// A refused name in a header, in the site ladders. The files that include the
/// header stay, and a file that does not include it moves. With the name in a
/// lambda of its `static_assert` nothing is published: verify accepts neither of the files
/// that include it (`unsupported local/closure-owner`, equal before and after),
/// though the run edits neither (WP-571). Before that rule the third file's
/// function moved here too, in a right image. The comparison does
/// not decide them (WP-794, `closed_world_limits.rs`), as no edit
/// reaches the two files. WP-643 is to let verify read them.
#[test]
fn wp569_ladder_limit_the_files_that_include_a_refused_name() {
    for (tag, value) in [("header-name", "DEPK()"), ("header-lambda", LAMBDA)] {
        let files = header_with(value);
        let files = texts(&files);
        if value == LAMBDA {
            withheld(tag, &files, &[], Some(NOT_REACHED), &["a.cpp", "b.cpp"]);
        } else {
            let ((stop, _, lines), _) = run(tag, &files, &[]);
            assert_eq!((stop.as_str(), lines), ("refusal_free", vec![THIRD.to_owned()]), "{tag}");
        }
    }
}

/// A name that no edit can write, in a lambda in the default of a template parameter or in
/// a concept: the one pass ends `conflicts` at the name, whether the default or the concept
/// is used or not and whatever the kind of the lambda. With a use of the default the call
/// is a cause too.
#[test]
fn wp569_a_name_in_a_default_or_a_concept_is_refused_used_or_not() {
    let generic = "[](auto) { return DEPK(); }(0)";
    for (kind, lambda) in [("plain", LAMBDA), ("generic", generic)] {
        let default = format!("template <int N = {lambda}> int df() {{ return N; }}");
        let concept = format!("template <class T> concept C = {lambda} == 4;");
        let call = "sema_ovl_no_viable_function_in_call a.cpp:5";
        for (place, declaration, used, causes) in [
            ("default", &default, "int u() { return df<>(); }", &[call, NAME][..]),
            ("concept", &concept, "int u() { return C<int> ? 1 : 0; }", &[NAME]),
        ] {
            let tag = format!("{place}-{kind}");
            let unused = refused("c++20", &format!("{tag}-unused"), "", declaration);
            assert_eq!(unused, [NAME], "{tag}");
            let body = format!("{declaration} {used}");
            assert_eq!(refused("c++20", &format!("{tag}-used"), "", &body), causes, "{tag}");
        }
    }
}

const ENUMERATION: &str = "template <int N> struct Q { enum class E { ea = 4 }; };";

/// A name that no edit can write, inside a `using enum` declaration in a class or a block:
/// the one pass ends `conflicts`, as at namespace scope
/// ([`wp569_a_using_enum_at_namespace_scope_and_a_deduction_guide_are_refused`]).
#[test]
fn wp569_a_name_in_a_using_enum_in_a_class_or_a_block_is_refused() {
    let class = "struct K { using enum Q<DEPK()>::E; };";
    assert_eq!(refused("c++20", "using-enum-class", ENUMERATION, class), [NAME]);
    let block = "int f() { using enum Q<DEPK()>::E; return static_cast<int>(ea); }";
    let causes = ["sema_undeclared_var_use a.cpp:5", NAME];
    assert_eq!(refused("c++20", "using-enum-block", ENUMERATION, block), causes);
}

/// - A name that no edit can write inside a `using enum` declaration at namespace scope,
///   or in a parameter's type of a deduction guide that is no template: the one pass ends
///   `conflicts` at the name, in a lambda or not. Where the lambda is, its value is no
///   constant either.
/// - A lambda there in a guide template: the unit cannot be planned (`unit_unknown`), with
///   such a name or without one, and the one pass ends `conflicts` for that.
#[test]
fn wp569_a_using_enum_at_namespace_scope_and_a_deduction_guide_are_refused() {
    let causes = ["sema_cce_not_implicitly_convertible a.cpp:5", NAME];
    for (tag, name, causes) in
        [("using-enum-plain", "DEPK()", &causes[1..]), ("using-enum-lambda", LAMBDA, &causes)]
    {
        let body = format!("using enum Q<{name}>::E;");
        assert_eq!(refused("c++20", tag, ENUMERATION, &body), causes, "{tag}");
    }
    let argument = "template <int> struct Arg {};";
    let class = "template <class T> struct Dg { Dg(T *, int) {} };";
    for (tag, name, causes) in
        [("guide-plain", "DEPK()", &causes[1..]), ("guide-lambda", LAMBDA, &causes)]
    {
        let guide = format!("{class} Dg(Arg<{name}>) -> Dg<int>;");
        assert_eq!(refused("c++20", tag, argument, &guide), causes, "{tag}");
    }
    for (tag, lambda) in
        [("guide-template", LAMBDA), ("guide-template-no-name", "[] { return 4; }()")]
    {
        let guide = format!("{class} template <class T> Dg(T *, Arg<{lambda}>) -> Dg<T>;");
        let root = test_root(&format!("wp569-limits-{tag}"));
        let files = [("a.cpp", &*source(argument, &guide)), OTHER, ("dep/dep.h", DEP)];
        let (code, said) = wp343_migrate(&root, "c++20", &files, &["a.cpp", "b.cpp"], &[]);
        assert_eq!(code, 1, "{tag}: {said}");
        let error = "unit_unknown: ownership_unkeyed: made entity legacy::<deduction guide for Dg>";
        assert!(said.contains(error), "{tag}: {said}");
        let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
        assert_eq!(get_str(&summary, "stop_reason"), Some("conflicts"), "{tag}: {said}");
        assert!(!root.join("final.patch").exists(), "{tag}: {said}");
    }
}

/// A use through a namespace-scope `using enum E;`, from inside `legacy`, in the same
/// opening or in another, or from outside (`legacy::a`). Everything moves, and the name
/// outside is respelled (`spec/landed/migrate/WP-1037.md` §1).
#[test]
fn wp569_a_use_through_a_using_enum_at_namespace_scope_moves() {
    let scoped = "enum class E { a = 4 }; using enum E;";
    let inside = "int g() { return static_cast<int>(a); }";
    let outside = "}\nint g() { return static_cast<int>(legacy::a); }\nnamespace legacy {";
    let reopened = format!("}}\n// apart\n// apart\nnamespace legacy {{ {inside}");
    for (tag, user, call) in [
        ("use-outside", outside, "g()"),
        ("use-inside", inside, "legacy::g()"),
        ("use-inside-reopened", &reopened, "legacy::g()"),
    ] {
        let program = source("", &format!("{scoped} {user}"));
        let program = format!("{program}int main() {{ return {call}; }}\n");
        for standard in ["c++20", "c++23"] {
            let tag = format!("limits-{tag}-{standard}");
            let (patch, report, summary, values) =
                migrated_with(&both_gcc(), &tag, standard, &[], &program, DEP);
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
            wp343_verified(&tag, &report, &patch);
            let added = patch.lines().filter(|l| l.starts_with('+') && !l.starts_with("+++"));
            let moved = program.replace("legacy", "acme");
            let moved = moved.lines().filter(|line| line.contains("acme"));
            assert_eq!(added.map(|l| &l[1..]).collect::<Vec<_>>(), moved.collect::<Vec<_>>());
            assert_eq!(values.len(), 2, "{tag}: the program and its image");
            assert!(values.iter().flatten().all(|&value| value == 4), "{tag}: {values:?}");
        }
    }
}
