//! Probes: a second run with the proposed lines has to publish what `--back-out` does.
use super::*;

const ZZ_OPEN: &str =
    "#define OPEN namespace legacy\n#define BOTH(N, ...) OPEN { } namespace N { __VA_ARGS__ }\n";

/// The run with the lines that it proposed publishes what `--back-out` does.
#[track_caller]
fn zz_again(tag: &str, files: &Files) {
    let root = |pass: &str| test_root(&format!("zz-wp980-{tag}-{pass}"));
    let first_root = root("first");
    let first = ran(&first_root, files, "c++17", JUDGED, None);
    first.refused();
    let lines = file(&first_root, "steps.proposed");
    let second = ran(&root("second"), files, "c++17", JUDGED, Some(&lines));
    let by_itself = [JUDGED, &["--back-out"]].concat();
    let before = ran(&root("before"), files, "c++17", &by_itself, None);
    assert_eq!(second.code, 0, "{tag}: {lines}\n{}", second.out);
    assert!(second.published() == before.published(), "{tag}: {lines}\n{}", second.out);
}

fn zz_one(written: &str, again: &str, main: &str, pre: &str) -> String {
    format!(
        "{pre}{ZZ_OPEN}BOTH(legacy, {written})\nnamespace legacy {{ {again} }}\nint main() {{ {main} }}\n"
    )
}

/// Two units have a `static` function of one name, and only one is kept back.
#[test]
fn zz_review_820_static_of_one_name_in_two_units() {
    let m =
        zz_one("static int g() { return 1; }", "static int g();", "return legacy::g() - 1;", "");
    let b =
        "namespace legacy { static int g() { return 2; } }\nint use_b() { return legacy::g(); }\n";
    zz_again("static", &vec![("m.cpp", m), ("b.cpp", b.into())]);
}

/// A class that is kept back and a variable of its name that is not.
#[test]
fn zz_review_820_class_and_variable_of_one_name() {
    let m = zz_one(
        "struct v { int a = 1; };",
        "struct v; int v = 2;",
        "struct legacy::v x; return x.a + legacy::v - 3;",
        "",
    );
    zz_again("class-var", &vec![("m.cpp", m)]);
}

/// A using-declaration stays for the opening.
#[test]
fn zz_review_820_using_declaration() {
    let m = zz_one(
        "using ::gg;",
        "using ::gg;",
        "return legacy::gg() - 1;",
        "int gg() { return 1; }\n",
    );
    zz_again("using", &vec![("m.cpp", m)]);
}
