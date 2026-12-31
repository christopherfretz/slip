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

/// The alias's target is itself an alias, read-only, of a namespace that moves. The target is
/// the new path of the namespace that it names, not of the one that holds that. The image is
/// published, and the program returns 0 before and after (`migrate_at` runs both).
#[test]
fn wp1036_an_alias_of_a_read_only_alias_names_the_moved_namespace() {
    let part = "#pragma once\nnamespace legacy::proj::inst { inline int part() { return 6; } }\n";
    let alias =
        "#pragma once\n#include \"part.h\"\nnamespace legacy::proj { namespace L = inst; }\n";
    let own = "#pragma once\n#include \"dep/al.h\"\n\
        namespace legacy::proj::inst { enum Id { real_id = 1 }; }\n";
    let unit = "#pragma once\n#include \"own.h\"\nnamespace legacy::proj::unit {\n\
        namespace V = L;\ninline int h() { return V::real_id; }\n}\n";
    let main = "#include \"u.h\"\nint main() { return legacy::proj::unit::h() == 1 ? 0 : 1; }\n";
    let files = [("dep/part.h", part), ("dep/al.h", alias), ("own.h", own), ("u.h", unit)];
    let run = migrate_at("gnu++23", "wp1036-alias-of-alias", main, &files, "", ONE_PASS, None);
    assert_eq!((run.stop(), run.code), ("refusal_free", 0), "{:?}", run.summary);
    let new = "\n+namespace acme::proj::unit {\n+namespace V = ::acme::proj::inst;\n \
        inline int h() { return V::real_id; }\n";
    assert!(run.patch.contains(new), "{}", run.patch);
}

/// Nothing is published, and a reader of `u.h` does not find the namespace of a directive.
/// `text` is what the header has before its block and in it, `b` the header that `b.cpp` reads
/// first and what `b()` returns. `refused`: whether a directive has no text that can be written.
#[track_caller]
fn left(name: &str, dep: &[(&str, &str)], text: [&str; 2], b: [&str; 2], refused: bool) {
    let first = format!("#include \"{}\"\n", dep[0].0);
    let ([before, inside], [b_first, returned]) = (text, b);
    let header = format!(
        "#pragma once\n{first}{before}namespace legacy::proj::unit {{\n{inside}\
         inline int h() {{ return real_id; }}\n}}\n"
    );
    let b = format!("#include \"{b_first}\"\n#include \"u.h\"\nint b() {{ return {returned}; }}\n");
    let files = [dep, &[("u.h", &*header), ("b.cpp", &*b)]].concat();
    let root = test_root(&format!("wp1036-{name}"));
    let (code, said, summary) =
        run_to_end(&root, "40", MAIN, "", &files, (ONE_PASS, "c++23"), |_| ());
    let stop = get_str(&summary, "stop_reason");
    assert_eq!((code, stop), (1, Some("conflicts")), "{name}: {said}");
    assert!(!root.join("final.patch").exists(), "{name}: {said}");
    let text = fs::read_to_string(root.join("summary.json")).unwrap();
    assert_eq!(text.contains("\"directive_visibility_unknown\""), refused, "{name}: {text}");
    assert!(text.contains("expected namespace name"), "{name}: {text}");
}

const H: &str = "legacy::proj::unit::h()";

/// Today's behaviour. A part of the namespace that moves is read-only and only one reader has
/// it, so the other has no view of the old namespace. Where nothing is found in the part, U1
/// decides `refuse_visibility` for the first directive. Where `b()` finds `part` through it, U1
/// decides a guarded pair, whose first line is the old directive. In both the second directive,
/// which is found through the first, is contested. The old spelling names nothing in the other
/// reader.
#[test]
fn wp1036_a_directive_is_left_where_one_reader_has_a_part_that_stays() {
    let part = "#pragma once\nnamespace legacy::proj::inst { inline int part() { return 6; } }\n";
    let dep = [("inst.h", INST), ("dep/part.h", part)];
    let text = ["using namespace legacy;\nusing namespace proj::inst;\n", ""];
    left("part", &dep, text, ["dep/part.h", H], true);
    let used = format!("{H} + part() - 6");
    left("part-used", &dep, text, ["dep/part.h", &used], false);
}

/// Today's behaviour. The relative name is another namespace in each reader, so no one text is
/// right for both. U1 keeps the directive, and its target finds nothing after the move. The
/// nearer namespace is read-only, or owned and moves.
#[test]
fn wp1036_a_directive_is_left_where_two_readers_find_two_namespaces() {
    let near = "#pragma once\nnamespace legacy::proj::vend { enum N { real_id = 1 }; }\n";
    for (name, file) in [("near-read-only", "dep/near.h"), ("near-owned", "near.h")] {
        let dep = [("dep/vend.h", VEND), (file, near)];
        left(name, &dep, ["", "using namespace vend;\n"], [file, H], true);
    }
}
