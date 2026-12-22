//! Probes of `spec/landed/harness/WP-586.md` §3: which compiles of the migrated
//! build read the regenerated file, and whether the check says so.

use super::*;

/// The regenerated include compiles, and says it is the unmigrated one.
const REGENERATED: &str =
    "file(WRITE \"${CMAKE_BINARY_DIR}/include/tiny.inc\" \"#define VALUE 1\\n\")\n";
/// `side()` is the `VALUE` its compile read.
const SIDE: &str = "#include \"tiny.inc\"\nextern \"C\" int side(void) { return VALUE; }\n";
/// The program fails unless every part of it read the migrated value.
const MAIN: &str = "extern \"C\" int check(void);\nextern \"C\" int side(void);\n\
     int main() { return check() == 0 && side() == 2 ? 0 : 1; }\n";

fn outcome(extra: &str) -> (Result<bool, String>, Option<i32>) {
    let m = Migrated::new();
    m.write("src/extra.cmake", &format!("{REGENERATED}{extra}"));
    m.write("src/side.cpp", SIDE);
    m.write("src/main.cpp", MAIN);
    let run = m.run();
    let _reaper = m.reaper(&run);
    let side = m.prepare(&run).unwrap();
    let built = m.built(&side).map(|b| b.ok);
    let exit =
        Command::new(m.side.layout().build.join("tiny")).status().ok().and_then(|s| s.code());
    eprintln!("{built:?} exit {exit:?}");
    (built, exit)
}

fn custom(object: &str) -> String {
    format!(
        "add_custom_command(OUTPUT {object} DEPENDS side.cpp\n\
         COMMAND ${{CMAKE_CXX_COMPILER}} -I${{CMAKE_BINARY_DIR}}/include -c\n\
         ${{CMAKE_SOURCE_DIR}}/side.cpp -o {object})\n\
         add_custom_target(side_object DEPENDS {object})\nadd_dependencies(tiny side_object)\n\
         target_link_libraries(tiny PRIVATE ${{CMAKE_BINARY_DIR}}/{object})\n"
    )
}

/// Control: the object of an unlisted compile is seen.
#[test]
fn zz_an_unlisted_compile_that_leaves_an_o_is_an_error() {
    assert_part(&outcome(&custom("side.o")).0.unwrap_err(), "no listed compile command writes");
}

/// The same compile, its object named `.obj`: the binary has the regenerated
/// file's value, so the build must not pass.
#[test]
fn zz_an_unlisted_compile_under_another_extension_is_an_error() {
    let (built, exit) = outcome(&custom("side.obj"));
    assert!(built.is_err() || exit == Some(0), "build {built:?}, exit {exit:?}");
}

/// A compile whose object the build removes again.
#[test]
fn zz_an_unlisted_compile_whose_object_is_removed_is_an_error() {
    let (built, exit) = outcome(
        "add_custom_command(OUTPUT libside.a DEPENDS side.cpp\n\
         COMMAND ${CMAKE_CXX_COMPILER} -I${CMAKE_BINARY_DIR}/include -c\n\
         ${CMAKE_SOURCE_DIR}/side.cpp -o side.o\n\
         COMMAND ${CMAKE_AR} rcs libside.a side.o COMMAND ${CMAKE_COMMAND} -E rm side.o)\n\
         add_custom_target(side_object DEPENDS libside.a)\nadd_dependencies(tiny side_object)\n\
         target_link_libraries(tiny PRIVATE ${CMAKE_BINARY_DIR}/libside.a)\n",
    );
    assert!(built.is_err() || exit == Some(0), "build {built:?}, exit {exit:?}");
}

/// A launcher the project sets takes the overlay out of the real command.
#[test]
fn zz_a_launcher_that_drops_the_overlay_is_an_error() {
    let (built, exit) = outcome(
        "file(WRITE \"${CMAKE_BINARY_DIR}/launch.sh\" \"#!/bin/sh\\nfor a; do shift\\n\
         case \\\"$a\\\" in -ivfsoverlay) skip=1; continue;; esac\\n\
         [ -n \\\"$skip\\\" ] && { skip=; continue; }\\nset -- \\\"$@\\\" \\\"$a\\\"\\n\
         done\\nexec \\\"$@\\\"\\n\")\n\
         add_library(sidelib STATIC side.cpp)\n\
         target_include_directories(sidelib PRIVATE \"${CMAKE_BINARY_DIR}/include\")\n\
         set_property(TARGET sidelib PROPERTY RULE_LAUNCH_COMPILE \"sh ${CMAKE_BINARY_DIR}/launch.sh\")\n\
         target_link_libraries(tiny PRIVATE sidelib)\n",
    );
    assert!(built.is_err() || exit == Some(0), "build {built:?}, exit {exit:?}");
}

/// A target left out of the database is seen by its object.
#[test]
fn zz_a_target_left_out_of_the_database_is_an_error() {
    let (built, _) = outcome(
        "add_library(sidelib STATIC side.cpp)\n\
         target_include_directories(sidelib PRIVATE \"${CMAKE_BINARY_DIR}/include\")\n\
         set_target_properties(sidelib PROPERTIES EXPORT_COMPILE_COMMANDS OFF)\n\
         target_link_libraries(tiny PRIVATE sidelib)\n",
    );
    assert_part(&built.unwrap_err(), "no listed compile command writes");
}

/// A precompiled header that includes the generated file is made from the
/// sealed copy.
#[test]
fn zz_a_precompiled_header_reads_the_frozen_file() {
    let (built, exit) = outcome(
        "add_library(sidelib STATIC side.cpp)\n\
         target_include_directories(sidelib PRIVATE \"${CMAKE_BINARY_DIR}/include\")\n\
         target_precompile_headers(sidelib PRIVATE \"${CMAKE_BINARY_DIR}/include/tiny.inc\")\n\
         target_link_libraries(tiny PRIVATE sidelib)\n",
    );
    assert_eq!((built, exit), (Ok(true), Some(0)));
}

/// A rule that writes the generated file again during the build, twice built.
#[test]
fn zz_a_rule_that_writes_the_file_during_the_build_changes_nothing() {
    let m = Migrated::new();
    m.write(
        "src/extra.cmake",
        "add_custom_target(again ALL COMMAND ${CMAKE_COMMAND} -E copy\n\
         ${CMAKE_SOURCE_DIR}/again.inc ${CMAKE_BINARY_DIR}/include/tiny.inc)\nadd_dependencies(tiny again)\n\
         add_executable(tiny2 main.cpp check.c)\nadd_dependencies(tiny2 again)\n\
         target_include_directories(tiny2 PRIVATE\n\
         \"${CMAKE_BINARY_DIR}/include\" \"${CMAKE_BINARY_DIR}/lib/llvm-config\")\n",
    );
    m.write("src/again.inc", "#error again\n");
    let run = m.run();
    let _reaper = m.reaper(&run);
    let side = m.prepare(&run).unwrap();
    assert!(m.built(&side).unwrap().ok);
    let make = |t: &str| side.build(t, &BTreeSet::new()).unwrap();
    assert!(make("tiny2").ok && make("clean").ok && make("tiny").ok);
    let now = fs::read_to_string(m.side.file(GENERATED)).unwrap();
    assert!(now.contains("again"), "{now}");
}

/// An overlay row that leaves a file as it is needs no hunk in the patch.
#[test]
fn zz_an_unchanged_overlay_file_needs_no_hunk() {
    let mut m = Migrated::new();
    let fixed = content(b"#define FIXED 1\n");
    let path = m.shared.dir.join(UNCHANGED).into_os_string().into_encoded_bytes();
    let files = &mut m.generated.overlay.as_mut().unwrap().files;
    files.push(OverlayFile { path, pre: fixed, post: fixed, spans: Vec::new() });
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let run = m.run();
    let _reaper = m.reaper(&run);
    m.prepare(&run).unwrap();
}

/// A compiler whose `--version` fails is refused, whatever it prints.
#[test]
fn zz_a_compiler_that_cannot_say_its_version_is_refused() {
    let m = Migrated::new();
    let mut run = m.run();
    let _reaper = m.reaper(&run);
    let broken = m.side.dir.with_file_name("broken");
    fs::write(&broken, "#!/bin/sh\necho clang version 19\nexit 1\n").unwrap();
    let mode = fs::metadata(&run.tools.cxx).unwrap().permissions();
    fs::set_permissions(&broken, mode).unwrap();
    run.tools.cxx = broken;
    assert!(m.prepare(&run).is_err());
}
