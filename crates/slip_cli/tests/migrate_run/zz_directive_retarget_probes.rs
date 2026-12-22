//! Programs whose directive target is found through another directive.
use super::*;

const OUTER: &str = "using namespace llvm;\nnamespace w {";
const EQ: &str = "#pragma once\nstruct E { int v; };\n\
                  namespace llvm { namespace sys { inline bool operator==(E, E) { return true; } int f(); } }\n";

/// The result of a ladder run is the original program or an image with its value.
fn keeps_its_value(tag: &str, header: &str, source: &str) {
    let source = format!("#include \"a.h\"\n{source}");
    let ran = run(tag, LL, &[("a.h", header), ("d.cpp", BODY), ("m.cpp", &source)], true);
    if ran.summary.get("overlay") != Some(&Value::Null) {
        let post = value(&ran.root, &ran.mains, true);
        assert_eq!(
            post,
            7,
            "{tag}: verify exit {}, image:\n{}",
            ran.verified().0,
            ran.image("m.cpp")
        );
    }
}

fn defaulted(before: &str, open: &str, close: &str) -> String {
    format!(
        "{before} namespace msys {{ inline bool operator==(E, E) {{ return false; }} }}\n{open} using namespace sys; \
         struct L {{ E e; bool operator==(const L&) const = default; }}; return L{{}} == L{{}} ? 7 : 50; {close}"
    )
}

/// `operator==` of a defaulted comparison is found through the directive alone.
#[test]
fn zz_a_defaulted_comparison_in_a_function_is_not_rebound() {
    let source = defaulted(OUTER, "int g() {", "} }\nint main() { return w::g(); }\n");
    keeps_its_value("zz-eq-function", EQ, &source);
}

#[test]
fn zz_a_defaulted_comparison_in_a_member_is_not_rebound() {
    let source = defaulted(
        OUTER,
        "struct S { int g() {",
        "} int k = 0; }; }\nint main() { return w::S{}.g(); }\n",
    );
    keeps_its_value("zz-eq-member", EQ, &source);
}

#[test]
fn zz_a_defaulted_comparison_in_a_lambda_is_not_rebound() {
    let source =
        defaulted(OUTER, "int g() { return [] {", "}(); } }\nint main() { return w::g(); }\n");
    keeps_its_value("zz-eq-lambda", EQ, &source);
}

/// The same with a target found lexically: the same result before this change.
#[test]
fn zz_a_defaulted_comparison_under_a_lexical_target_is_not_rebound() {
    let source = defaulted(
        "namespace llvm { namespace w {",
        "int g() {",
        "} } }\nint main() { return llvm::w::g(); }\n",
    );
    keeps_its_value("zz-eq-lexical", EQ, &source);
}

/// `operator+` of an array bound that is no constant expression.
#[test]
fn zz_an_operator_in_an_array_bound_is_not_rebound() {
    let header = "#pragma once\nenum U { u0, u1 };\n\
                  namespace llvm { namespace sys { inline int operator+(U, U) { return 7; } int f(); } }\n";
    let source = format!(
        "{OUTER} namespace msys {{ }} int g() {{ using namespace sys; return sizeof(char[u0 + u0 + 1]) == 8 ? 7 : 50; }} }}\n\
         int main() {{ return w::g(); }}\n"
    );
    keeps_its_value("zz-bound", header, &source);
}

/// The directive names `llvm::sys` before and has to name `llvm::msys` after.
#[test]
fn zz_a_block_scope_directive_keeps_its_nominee() {
    let source = format!(
        "#include \"a.h\"\n{OUTER} namespace msys {{ }} int g() {{ using namespace sys; return llvm::sys::f(); }} }}\n\
         int main() {{ return w::g(); }}\n"
    );
    let ran = run("zz-nominee", LL, &[("a.h", DECL), ("d.cpp", BODY), ("m.cpp", &source)], true);
    if ran.summary.get("overlay") != Some(&Value::Null) {
        let image = ran.image("m.cpp");
        assert!(
            !(image.contains("using namespace msys;") && ran.verified().0 == 0),
            "verify accepts a directive that names w::msys:\n{image}"
        );
    }
}

/// `fs` is found through a directive inside the moved namespace. Site ladders
/// moved these programs before this change.
#[test]
fn zz_a_component_found_through_an_inner_directive_still_moves() {
    let header = "#pragma once\nnamespace llvm { namespace sys { namespace v { namespace fs { int f(); } } using namespace v; } }\n";
    let body = "#include \"a.h\"\nint llvm::sys::v::fs::f() { return 7; }\n";
    let source = |s: &str| {
        format!(
            "#include \"a.h\"\nusing namespace llvm;\nusing namespace {s}::fs;\nint main() {{ return f(); }}\n"
        )
    };
    let ran =
        run("zz-inner", LL, &[("a.h", header), ("d.cpp", body), ("m.cpp", &source("sys"))], true);
    assert_eq!(ran.unwritten_retargets(), [], "the retarget is not written");
    assert_eq!(ran.movers(), (1, 0));
    assert_eq!(ran.image("m.cpp"), source("msys"));
    assert_eq!(value(&ran.root, &ran.mains, true), 7);
    assert_eq!(ran.verified().0, 0);
}

/// A directive whose retarget is not written is listed where a user of the run
/// can read it: the summary or one of the store's explain files.
#[test]
fn zz_an_unwritten_retarget_is_listed_in_the_run_report() {
    let source = "#include \"a.h\"\nnamespace p { using namespace llvm;\n#include \"u.h\"\nint g() { return f(); } }\n\
                  namespace q { using namespace o;\n#include \"u.h\"\nint g() { return e(); } }\n\
                  int main() { return p::g() + q::g(); }\n";
    let files =
        [("a.h", DECL2), ("d.cpp", BODY2), ("u.h", "using namespace sys;\n"), ("m.cpp", source)];
    let mut silent = Vec::new();
    for ladders in MODES {
        let ran = run("zz-listed", LL, &files, ladders);
        let mut text = fs::read_to_string(ran.root.join("summary.json")).unwrap();
        for entry in fs::read_dir(ran.root.join("store")).unwrap() {
            let path = entry.unwrap().path();
            if path.file_name().unwrap().to_string_lossy().contains("-explain.") {
                text += &String::from_utf8_lossy(&fs::read(path).unwrap());
            }
        }
        if !text.contains("directive_retarget_unavailable") {
            let rounds = rounds_of(&ran.summary).iter();
            let sets = rounds.filter(|r| get_str(r, "edit_set_id").is_some()).count();
            let mode = if ladders { "ladders" } else { "ordinary" };
            silent.push(format!(
                "{mode}: not in the report; first round's edit set lists {}; {sets} round(s) name an edit set",
                ran.unwritten_retargets().len()
            ));
        }
    }
    assert!(silent.is_empty(), "{silent:#?}");
}

/// Two readers of one directive below the root, which names a different
/// namespace in each: the run ends with a result, not with an apply error.
#[test]
fn zz_two_readers_of_one_directive_below_the_root_do_not_stop_the_run() {
    let header = "#pragma once\nnamespace llvm { namespace sys { namespace fs { int f(); } } }\n\
                  namespace o { namespace sys { namespace fs { inline int e() { return 0; } } } }\n";
    let body = "#include \"a.h\"\nint llvm::sys::fs::f() { return 7; }\n";
    let files = [
        ("a.h", header),
        ("d.cpp", body),
        ("u.h", "using namespace sys::fs;\n"),
        (
            "m.cpp",
            "#include \"a.h\"\nusing namespace llvm;\n#include \"u.h\"\nint q();\nint main() { return f() + q(); }\n",
        ),
        (
            "q.cpp",
            "#include \"a.h\"\nusing namespace o;\n#include \"u.h\"\nint q() { return e(); }\n",
        ),
    ];
    let ran = run("zz-two-readers", LL, &files, true);
    if ran.summary.get("overlay") != Some(&Value::Null) {
        assert_eq!(value(&ran.root, &ran.mains, true), 7);
    }
}
