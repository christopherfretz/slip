//! WP-1036: the target of a namespace alias or of a using-directive that is written relative to
//! its block, in one pass that the digest judges. `spec/migrate.md`, the U3 decision, has the
//! rule of the alias. The forms of a directive that no reader's text is right for are listed in
//! `docs/wp/WP-1036.md`: the run publishes nothing, and the tests say so.
use super::one_pass::ONE_PASS;
use super::wp438_judge::run_to_end;
use super::wp571_split::migrate_at;
use super::*;

/// Read-only, and stays.
const VEND: &str =
    "#pragma once\nnamespace legacy::vend { enum Id { real_id = 1, other_id = 2 }; }\n";
/// The same, with an alias of it that stays too.
const OTHER: &str = "#pragma once\nnamespace legacy::vend { enum Id { real_id = 1 }; }\n\
    namespace legacy { namespace other = vend; }\n";
/// Owned, and moves.
const INST: &str =
    "#pragma once\nnamespace legacy::proj::inst { enum Id { real_id = 1, other_id = 2 }; }\n";
const MAIN: &str = "#include \"u.h\"\nint b();\n\
    int main() { return legacy::proj::unit::h() == 1 && b() == 1 ? 0 : 1; }\n";
const B: &str = "#include \"u.h\"\nint b() { return legacy::proj::unit::h(); }\n";

/// The alias moves with its block and its namespace stays, so the target is written from the
/// root. Both readers are published, and the program returns what it did. A target that is
/// itself an alias which stays keeps its name: the judge is given the path of what holds it.
#[test]
fn wp1036_an_alias_of_a_relative_name_is_published() {
    for (standard, dep, target, written) in [
        ("c++20", VEND, "vend", "::legacy::vend"),
        ("c++23", VEND, "vend", "::legacy::vend"),
        ("c++23", OTHER, "other", "legacy::other"),
    ] {
        let header = format!(
            "#pragma once\n#include \"dep/vend.h\"\nnamespace legacy::proj::unit {{\n\
             namespace V = {target};\ninline int h() {{ return V::real_id; }}\n}}\n"
        );
        let files = [("dep/vend.h", dep), ("u.h", &*header), ("b.cpp", B)];
        let tag = format!("wp1036-alias-{target}-{standard}");
        let run = migrate_at(standard, &tag, MAIN, &files, "", ONE_PASS, None);
        assert_eq!((run.stop(), run.code), ("refusal_free", 0), "{tag}: {:?}", run.summary);
        let new = format!(
            "\n+namespace acme::proj::unit {{\n+namespace V = {written};\n inline int h() \
             {{ return V::real_id; }}\n"
        );
        assert!(run.patch.contains(&new), "{tag}: {}", run.patch);
        // The patch applies to the sources, and gives the image that was built and run.
        let src = run.root.join("src");
        let mut git = proc::tool("git");
        git.args(["apply", "-p0", "../final.patch"]).current_dir(&src);
        let out = git.env("GIT_CEILING_DIRECTORIES", &*run.root).output().unwrap();
        assert!(out.status.success(), "{tag}: {}", String::from_utf8_lossy(&out.stderr));
        let moved = |text: &str| text.replace("legacy::proj::unit", "acme::proj::unit");
        let image = moved(&header).replace(&format!("V = {target}"), &format!("V = {written}"));
        for (file, text) in [("u.h", image), ("b.cpp", moved(B)), ("m.cpp", moved(MAIN))] {
            assert_eq!(fs::read_to_string(src.join(file)).unwrap(), text, "{tag}: {file}");
        }
    }
}

/// Nothing is published, and a reader of `u.h` does not find the namespace of a directive.
#[track_caller]
fn left(name: &str, dep: &[(&str, &str)], before: &str, inside: &str, b_first: &str) {
    let first = format!("#include \"{}\"\n", dep[0].0);
    let header = format!(
        "#pragma once\n{first}{before}namespace legacy::proj::unit {{\n{inside}\
         inline int h() {{ return real_id; }}\n}}\n"
    );
    let b = format!("#include \"{b_first}\"\n{B}");
    let files = [dep, &[("u.h", &*header), ("b.cpp", &*b)]].concat();
    let root = test_root(&format!("wp1036-{name}"));
    let (code, said, summary) =
        run_to_end(&root, "40", MAIN, "", &files, (ONE_PASS, "c++23"), |_| ());
    let stop = get_str(&summary, "stop_reason");
    assert_eq!((code, stop), (1, Some("conflicts")), "{name}: {said}");
    assert!(!root.join("final.patch").exists(), "{name}: {said}");
    let text = fs::read_to_string(root.join("summary.json")).unwrap();
    assert!(text.contains("\"directive_visibility_unknown\""), "{name}: {text}");
    assert!(text.contains("expected namespace name"), "{name}: {text}");
}

/// Today's behaviour. A part of the namespace that moves is read-only and only one reader has
/// it, so the other has no view of the old namespace: U1 decides `refuse_visibility` for the
/// first directive, and the second, which is found through it, is contested. Both keep the old
/// spelling, which names nothing in the other reader.
#[test]
fn wp1036_a_directive_is_left_where_one_reader_has_a_part_that_stays() {
    let part = "#pragma once\nnamespace legacy::proj::inst { inline int part() { return 6; } }\n";
    let directives = "using namespace legacy;\nusing namespace proj::inst;\n";
    left("part", &[("inst.h", INST), ("dep/part.h", part)], directives, "", "dep/part.h");
}

/// Today's behaviour. The relative name is another namespace in each reader, so no one text is
/// right for both. U1 keeps the directive, and its target finds nothing after the move.
#[test]
fn wp1036_a_directive_is_left_where_two_readers_find_two_namespaces() {
    let near = "#pragma once\nnamespace legacy::proj::vend { enum N { real_id = 1 }; }\n";
    let dep = [("dep/vend.h", VEND), ("dep/near.h", near)];
    left("near", &dep, "", "using namespace vend;\n", "dep/near.h");
}
