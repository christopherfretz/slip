//! Probes of `spec/landed/harness/WP-586.md` §2 and §3 with the real `slip`,
//! `cmake` and clang: each way a unit can reach a file under `build/`.

use super::*;

/// A corpus with `files` added to its sources, `cmake` after its include
/// directories, and `target` added to the registry; configured again.
fn variant(files: &[(&str, &str)], cmake: &str, target: &str) -> RealCorpus {
    let c = RealCorpus::new();
    for (name, text) in files {
        let path = c.layout.src.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let lists = c.layout.src.join("CMakeLists.txt");
    let text = fs::read_to_string(&lists).unwrap();
    let at = "add_library(Lib ";
    fs::write(&lists, text.replace(at, &format!("{cmake}{at}"))).unwrap();
    let registry = c.fx.root.join("bench/targets.toml");
    let old = fs::read_to_string(&registry).unwrap();
    fs::write(&registry, format!("{old}{target}")).unwrap();
    let out = std::process::Command::new("cmake").arg(&c.layout.build).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    c
}

fn error(c: &RealCorpus, target: &str) -> String {
    let (r, transcript) = c.run(target);
    eprintln!("{r:?}");
    let Err(Failure::Error(error)) = r else { panic!("{r:?}\n{transcript}") };
    error
}

fn child(name: &str, keys: &str) -> String {
    format!("[own.{name}]\nbase = \"own\"\ntier = \"manual\"\nstate = \"planned\"\n{keys}")
}

const UNLISTED: &str = "configure_file(tools/other.in include/gen2/other.inc COPYONLY)\n";
const OTHER: &str = "#define OTHER 1\n";
const NAMED: &str = "build/include/gen2/other.inc (read by ";

/// `lib/a.cpp` with `line` before its includes.
fn unit(line: &str) -> String {
    format!(
        "{line}\n#include \"lib/a.h\"\nnamespace legacy {{\n\
         int total(const Entry &e) {{ return e.value() + first() + CONFIG; }}\n}}\n"
    )
}

#[track_caller]
fn unlisted(files: &[(&str, &str)], cmake: &str) {
    let mut all = vec![("tools/other.in", OTHER)];
    all.extend(files);
    let c = variant(&all, &format!("{UNLISTED}{cmake}"), "");
    let error = error(&c, "own.child");
    assert!(error.contains(NAMED) && error.contains("neither in `generated`"), "{error}");
}

#[test]
fn zz_a_force_included_file_is_audited() {
    unlisted(&[], "add_compile_options(-include ${CMAKE_BINARY_DIR}/include/gen2/other.inc)\n");
}

#[test]
fn zz_a_file_only_asked_for_by_has_include_is_audited() {
    let a = unit("#if __has_include(\"gen2/other.inc\")\nstatic int x = 1;\n#endif");
    unlisted(&[("lib/a.cpp", &a)], "");
}

#[test]
fn zz_a_file_reached_from_a_generated_header_is_audited() {
    let c = "#ifndef CONFIG_H\n#define CONFIG_H\n#define CONFIG 1\n#include \"../gen2/other.inc\"\n#endif\n";
    unlisted(&[("tools/config.in", c)], "");
}

#[test]
fn zz_a_source_link_to_a_generated_file_is_audited() {
    let a = unit("#include \"lib/link.inc\"");
    unlisted(
        &[("lib/a.cpp", &a)],
        "file(CREATE_LINK ${CMAKE_BINARY_DIR}/include/gen2/other.inc \
         ${CMAKE_SOURCE_DIR}/lib/link.inc SYMBOLIC)\n",
    );
}

#[test]
fn zz_a_read_only_link_to_an_unlisted_file_is_audited() {
    let a = unit("#include \"ro/link.inc\"");
    unlisted(
        &[("lib/a.cpp", &a)],
        "file(MAKE_DIRECTORY ${CMAKE_BINARY_DIR}/include/ro)\n\
         file(CREATE_LINK ${CMAKE_BINARY_DIR}/include/gen2/other.inc \
         ${CMAKE_BINARY_DIR}/include/ro/link.inc SYMBOLIC)\n",
    );
}

#[test]
fn zz_other_spellings_of_an_unlisted_file_are_audited() {
    let a = unit("#include \"gen/.././/gen2/../gen2//other.inc\"");
    unlisted(
        &[("lib/a.cpp", &a)],
        "include_directories(${CMAKE_BINARY_DIR}/../build/./include/)\n",
    );
}

#[test]
fn zz_an_embedded_file_is_audited() {
    let a = unit("static const char blob[] = {\n#embed \"gen2/other.inc\"\n};");
    let c = variant(
        &[("tools/other.in", OTHER), ("lib/a.cpp", &a)],
        &format!("{UNLISTED}add_compile_options(--embed-dir=${{CMAKE_BINARY_DIR}}/include)\n"),
        "",
    );
    let (r, t) = c.run("own.child");
    eprintln!("{r:?}\n{t}");
    assert!(!matches!(r, Ok(true)), "{t}");
}

/// The owned file through a linked directory: refused, not built.
#[test]
fn zz_an_owned_file_through_a_linked_directory_is_refused() {
    let a = unit("#include \"alias/table.inc\"");
    let c = variant(
        &[("lib/a.cpp", &a)],
        "file(CREATE_LINK gen ${CMAKE_BINARY_DIR}/include/alias SYMBOLIC)\n",
        "",
    );
    let error = error(&c, "own.child");
    assert!(error.contains(TABLE) && error.contains("through a link"), "{error}");
}

/// The owned file by other spellings: audited and compiled from the frozen copy.
#[test]
fn zz_an_owned_file_by_other_spellings_is_built_frozen() {
    let a = unit("#include \"gen/.././/ro/../gen//table.inc\"");
    let c = variant(
        &[("lib/a.cpp", &a)],
        "include_directories(BEFORE ${CMAKE_BINARY_DIR}/../build/./include/)\n",
        "",
    );
    c.passes("own.tests");
}

/// A unit's own main file is generated and owned.
#[test]
fn zz_an_owned_generated_main_file_is_built_frozen() {
    let unit = "#include \"lib/a.h\"\nnamespace legacy {\nint extra() { return first(); }\n}\n";
    let c = variant(
        &[("tools/unit.in", unit)],
        "configure_file(tools/unit.in lib/unit.cpp COPYONLY)\n\
         add_library(Extra STATIC ${CMAKE_BINARY_DIR}/lib/unit.cpp)\n",
        &child("unit", "generated = [\"build/include/gen/table.inc\", \"build/lib/unit.cpp\"]\n"),
    );
    let (r, t) = c.run("own.unit");
    eprintln!("{t}");
    assert!(matches!(r, Ok(true)), "{r:?}\n{t}");
    assert!(t.contains("build/lib/unit.cpp (rewritten)"), "{t}");
}

/// A class both a hand-written and a generated file declare, one declared
/// twice, and a file with DOS line ends.
#[test]
fn zz_the_split_adds_up_for_shared_and_repeated_classes() {
    let table = "#ifndef TABLE_INC\r\n#define TABLE_INC\r\nnamespace legacy {\r\n\
         class Entry;\r\nclass Entry;\r\nclass Entry {\r\npublic:\r\n  int value() const { return 3; }\r\n\
         int out() const;\r\n};\r\nclass Mine;\r\n\
         inline int first() { return Entry().value(); }\r\n}\r\n#endif\r\n";
    let a = "namespace legacy {\nclass Entry;\nclass Mine {};\n}\n#include \"lib/a.h\"\n\
         namespace legacy {\nint Entry::out() const { return 1; }\n\
         int total(const Entry &e) { return e.value() + first() + CONFIG; }\n}\n";
    let c = variant(&[("tools/table.in", table), ("lib/a.cpp", a)], "", "");
    let t = c.passes("own.tests");
    let line = t.lines().find(|l| l.starts_with("target=")).unwrap();
    eprintln!("{line}");
    for part in [" moved_generated=100.0%(1/1) ", " moved_hand_written=100.0%(3/3) "] {
        assert!(line.contains(part), "no{part}in {line}");
    }
    assert!(line.contains(" declared_in_both=2 "), "{line}");
}

/// An owned file with a space in its name.
#[test]
fn zz_an_owned_file_with_a_space_is_built_frozen() {
    let inc =
        "#ifndef SP\n#define SP\nnamespace legacy {\ninline int sp() { return 1; }\n}\n#endif\n";
    let a = unit("#include \"gen/a b.inc\"\nint use_sp() { return legacy::sp(); }");
    let c = variant(
        &[("tools/sp.in", inc), ("lib/a.cpp", &a)],
        "configure_file(tools/sp.in \"include/gen/a b.inc\" COPYONLY)\n",
        "",
    );
    let (r, t) = c.run("own.dir");
    assert!(matches!(r, Ok(true)), "{r:?}\n{t}");
    assert!(t.contains("build/include/gen/a b.inc (rewritten)"), "{t}");
}

/// A function the generated file declares and a hand-written one defines is
/// hand-written; a member specialization is no unit, also of a file-local class.
#[test]
fn zz_the_split_knows_definitions_and_member_specializations() {
    let table = "#ifndef TABLE_INC\n#define TABLE_INC\nnamespace legacy {\n\
         class Entry {\npublic:\n  int value() const { return 3; }\n\
         template <class T> int pick(T) const { return 1; }\n};\n\
         template <> inline int Entry::pick<int>(int) const { return 2; }\n\
         int defined_elsewhere();\n\
         inline int first() { return Entry().value(); }\n}\n#endif\n";
    let a = "#include \"lib/a.h\"\nnamespace legacy {\n\
         int defined_elsewhere() { return 1; }\n\
         namespace {\nstruct Local {\n  template <class T> int pick(T) { return 1; }\n};\n\
         template <> int Local::pick<int>(int) { return 2; }\n}\n\
         int total(const Entry &e) {\n\
         return e.value() + first() + CONFIG + Local().pick(1) + e.pick(1); }\n}\n";
    let c = variant(&[("tools/table.in", table), ("lib/a.cpp", a)], "", "");
    let (r, t) = c.run("own.tests");
    let line = t.lines().find(|l| l.starts_with("target=")).unwrap_or_default().to_owned();
    eprintln!("{r:?} {line}");
    assert!(matches!(r, Ok(true)), "{r:?}\n{t}");
    assert!(line.contains(" declared_in_both=1 "), "{line}");
}

/// Every build of a run is checked: the build of `built` leaves an object that
/// no listed command writes.
#[track_caller]
fn stray_object(built: &str, target: &str, keys: &str) {
    let c = variant(&[("dep/side.txt", "int side() { return 1; }\n")], "", &child("extra", keys));
    let lists = c.layout.src.join("CMakeLists.txt");
    let text = fs::read_to_string(&lists).unwrap();
    fs::write(
        &lists,
        format!(
            "{text}add_custom_command(TARGET {built} POST_BUILD COMMAND ${{CMAKE_CXX_COMPILER}}\n\
             -x c++ -c ${{CMAKE_SOURCE_DIR}}/dep/side.txt -o ${{CMAKE_BINARY_DIR}}/side.o)\n"
        ),
    )
    .unwrap();
    let error = error(&c, target);
    assert!(error.contains("no listed compile command writes"), "{error}");
}

#[test]
fn zz_the_build_of_a_target_without_tests_is_checked() {
    stray_object("Lib", "own.child", "");
}

#[test]
fn zz_the_build_of_a_test_binary_is_checked() {
    stray_object("T2", "own.tests", "");
}

#[test]
fn zz_the_build_of_a_closure_target_is_checked() {
    stray_object("T1", "own.extra", "tests = [\"T2\"]\nclosure_targets = [\"T1\"]\n");
}

/// A companion patch that fits only at an offset fails a run with the key.
#[test]
fn zz_a_companion_patch_at_an_offset_fails_the_run() {
    let c = variant(
        &[],
        "",
        &child(
            "extra",
            "tests = [\"T1\", \"T2\"]\n[[own.extra.patch]]\npath = \"bench/more.patch\"\n\
             why = \"w\"\nuntil = \"u\"\n",
        ),
    );
    fs::write(
        c.fx.root.join("bench/more.patch"),
        "--- lib/a.h\n+++ lib/a.h\n@@ -3,4 +3,5 @@\n #ifndef A_H\n #define A_H\n+// more\n \
         #include \"gen/table.inc\"\n #include \"ro/config.h\"\n",
    )
    .unwrap();
    let error = error(&c, "own.extra");
    assert!(error.contains("does not apply exactly"), "{error}");
}
