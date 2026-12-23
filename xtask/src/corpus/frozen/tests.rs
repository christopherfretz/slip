use slip_model::overlay::OverlayFile;

use super::*;
use crate::case_scratch::Scratch;
use crate::corpus::Corpus;
use crate::corpus::build_env::Jobserver;
use crate::corpus::generated::tests::{content, corpus, scratch};
use crate::corpus::support_tests::{DEFAULT_TEST_TIMEOUT, Reaper, Tools};

mod zz_own_overlay;

const GENERATED: &str = "build/include/tiny.inc";
const UNCHANGED: &str = "build/lib/llvm-config/also.h";
const SOURCE: &str = "src/expected.h";
const PATCH: &str = "--- build/include/tiny.inc\n+++ build/include/tiny.inc\n\
     @@ -1,3 +1,3 @@\n // one\n-#define VALUE 1\n+#define VALUE 2\n // two\n\
     --- src/expected.h\n+++ src/expected.h\n@@ -1 +1 @@\n-#define EXPECTED 1\n+#define EXPECTED 2\n";
/// Writes the two generated files again, each as an error. What `project()`
/// would find out about the compilers by compiling is given: it takes most of a
/// configure step's time, and no test is about it.
const CMAKE: &str = r##"cmake_minimum_required(VERSION 3.16)
foreach(lang C CXX ASM)
  set(CMAKE_${lang}_COMPILER_ID_RUN 1)
  set(CMAKE_${lang}_COMPILER_ID Clang)
  set(CMAKE_${lang}_COMPILER_FORCED 1)
endforeach()
project(frozen C CXX ASM)
set_property(GLOBAL PROPERTY RULE_MESSAGES OFF)
set(CMAKE_SUPPRESS_REGENERATION ON)
file(WRITE "${CMAKE_BINARY_DIR}/include/tiny.inc" "#error regenerated include\n")
file(WRITE "${CMAKE_BINARY_DIR}/lib/llvm-config/also.h" "#error regenerated header\n")
add_library(tiny OBJECT main.cpp check.c start.S)
target_include_directories(tiny PRIVATE
  "${CMAKE_BINARY_DIR}/include" "${CMAKE_BINARY_DIR}/lib/llvm-config")
include(extra.cmake OPTIONAL)
"##;

/// A corpus whose migration changed one generated file and one source.
struct Migrated {
    _scratch: Scratch,
    row: Corpus,
    shared: Layout,
    side: Side,
    patch: PathBuf,
    generated: GeneratedRun,
}

impl Migrated {
    fn new() -> Self {
        let scratch = scratch("wp586-frozen");
        let shared = Layout::new(scratch.path(), "tiny");
        let write = |name: &str, text: &str| {
            let path = shared.dir.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        let (include, source) = ("// one\n#define VALUE 1\n// two\n", "#define EXPECTED 1\n");
        let fixed = "#define FIXED 1\n";
        write(GENERATED, include);
        write(UNCHANGED, fixed);
        write(SOURCE, source);
        write("src/CMakeLists.txt", CMAKE);
        let unit = "#include \"tiny.inc\"\n#include <also.h>\n#include \"expected.h\"\n\
                    #if VALUE != 2 || EXPECTED != 2 || FIXED != 1\n#error wrong image\n#endif\n";
        write("src/check.c", &format!("{unit}int check(void) {{ return 0; }}\n"));
        write("src/start.S", unit);
        write(
            "src/main.cpp",
            &format!("{unit}extern \"C\" int check(void);\nint main() {{ return check(); }}\n"),
        );
        let file = |name: &str, text: &str| OverlayFile {
            path: shared.dir.join(name).into_os_string().into_encoded_bytes(),
            pre: content(text.as_bytes()),
            post: content(text.replace(" 1\n", " 2\n").as_bytes()),
            spans: Vec::new(),
        };
        let overlay = Overlay {
            edits: Digest([1; 32]),
            files: vec![file(GENERATED, include), file(SOURCE, source)],
            spellings: Vec::new(),
            heads: Vec::new(),
            spelling_roles: Vec::new(),
            residue: Vec::new(),
        };
        let generated = GeneratedRun {
            root: shared.dir.clone(),
            inputs: [(GENERATED, include), (UNCHANGED, fixed)]
                .map(|(name, text)| (name.to_owned(), content_digest(text.as_bytes())))
                .into(),
            overlay: Some(overlay),
            rewritten: vec![GENERATED.to_owned()],
            blobs: BTreeSet::new(),
        };
        let patch = scratch.path().join("final.patch");
        fs::write(&patch, PATCH).unwrap();
        let work = scratch.path().join("work");
        fs::create_dir(&work).unwrap();
        let side = Side { dir: work.join("migrated") };
        Self { row: corpus("tiny"), shared, side, patch, generated, _scratch: scratch }
    }

    fn write(&self, name: &str, text: &str) {
        fs::write(self.shared.dir.join(name), text).unwrap();
    }

    fn run(&self) -> Run<'_> {
        let path = std::env::var_os("PATH").unwrap_or_default();
        Run {
            corpus: &self.row,
            shared: self.shared.clone(),
            tools: Tools::find(&self.row, Some(&path)).unwrap(),
            jobs: Jobserver::of_caller(None).unwrap(),
            path,
            work: self.side.dir.parent().unwrap().to_owned(),
            test_timeout: DEFAULT_TEST_TIMEOUT,
        }
    }

    fn reaper(&self, run: &Run<'_>) -> Reaper {
        Reaper {
            chmod: run.tools.chmod.clone(),
            sides: vec![self.side.clone()],
            kept: None,
            keep: false,
            done: false,
        }
    }

    fn copy_and_apply<'a>(&'a self, run: &'a Run<'a>) -> Result<MigratedSide<'a>, String> {
        MigratedSide::copy_and_apply(
            run,
            &self.side,
            &self.patch,
            Some(&self.generated),
            &mut Vec::new(),
        )
    }

    /// [`Migrated::copy_and_apply`] without the look at the compilers, which
    /// takes longer than the rest.
    fn prepare<'a>(&'a self, run: &'a Run<'a>) -> Result<MigratedSide<'a>, String> {
        run.copy(&self.side)?;
        let frozen = Frozen::apply(run, &self.side, &self.patch, &self.generated)?;
        Ok(MigratedSide { run, side: &self.side, frozen: Some(frozen) })
    }

    /// The error of the build's preparation with the patch `text`.
    fn refused(&self, text: &str) -> String {
        fs::write(&self.patch, text).unwrap();
        let run = self.run();
        let _reaper = self.reaper(&run);
        self.prepare(&run).err().unwrap_or_else(|| panic!("accepted the patch\n{text}"))
    }

    fn built(&self, side: &MigratedSide<'_>) -> Result<Built, String> {
        side.run.seal(&self.side)?;
        side.configure()?;
        side.build("tiny", &BTreeSet::new())
    }
}

#[track_caller]
fn assert_part(error: &str, part: &str) {
    assert!(error.contains(part), "no `{part}` in: {error}");
}

/// Writes the shell script `path`.
fn script(path: &Path, text: &str) {
    fs::write(path, format!("#!/bin/sh\n{text}\n")).unwrap();
    let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    fs::set_permissions(path, mode).unwrap();
}

/// Replaces the sealed file `path`.
fn tamper(path: &Path, text: &str) {
    fs::remove_file(path).unwrap();
    fs::write(path, text).unwrap();
}

/// WP-586 §3: every language of the migrated build reads the migrated copies,
/// though its configure step writes the files again; the corpus keeps its own.
/// A sealed copy, the overlay or a compile command that differs is an error.
#[test]
fn the_migrated_build_compiles_the_frozen_files() {
    let m = Migrated::new();
    // GNU patch warns about a read-only file; the corpus may have them.
    for name in [GENERATED, SOURCE] {
        seal(&m.shared.dir.join(name)).unwrap();
    }
    let run = m.run();
    let _reaper = m.reaper(&run);
    let side = m.copy_and_apply(&run).unwrap();
    // Root gets no warning, so look at the patched copy too.
    assert!(!fs::metadata(m.side.file(SOURCE)).unwrap().permissions().readonly());
    let built = m.built(&side).unwrap();
    assert!(built.ok, "{:?}", built.failures);

    let read = |path: PathBuf| fs::read_to_string(path).unwrap();
    assert_eq!(read(m.side.file(GENERATED)), "#error regenerated include\n");
    assert_eq!(read(m.side.file(SOURCE)), "#define EXPECTED 2\n");
    assert_eq!(read(m.shared.dir.join(SOURCE)), "#define EXPECTED 1\n");
    assert_eq!(read(m.shared.dir.join(GENERATED)), "// one\n#define VALUE 1\n// two\n");

    // The assembler's command is checked like the others.
    let verify = || side.frozen.as_ref().unwrap().verify(&run, &m.side.layout());
    let database = m.side.layout().database();
    let db = read(database.clone());
    assert_eq!(db.matches("-ivfsoverlay").count(), 3, "{db}");
    let frozen = side.frozen.as_ref().unwrap();
    let command = |from: &str, to: &str, error: &str| {
        for at in 0..3 {
            // The `at`-th occurrence: one for each compile command.
            let (i, _) = db.match_indices(from).nth(at).unwrap();
            fs::write(&database, format!("{}{to}{}", &db[..i], &db[i + from.len()..])).unwrap();
            assert_part(&verify().unwrap_err(), error);
        }
        fs::write(&database, &db).unwrap();
        verify().unwrap();
    };
    let flag = format!("-ivfsoverlay {}", frozen.vfs);
    command(&flag, "", "not exactly one VFS overlay");
    command(&flag, &format!("{flag} {flag}"), "not exactly one VFS overlay");
    command(&flag, &format!("{flag} -vfsoverlay /x"), "not exactly one VFS overlay");
    command(&flag, "-ivfsoverlay /x", "another VFS overlay than the frozen files'");
    command(&flag, &format!("{flag} @flags.rsp"), "`@flags.rsp` hides arguments");
    command(&flag, &format!("{flag} --config=/x.cfg"), "hides arguments");
    // `cl` mode has another flag for an overlay and ignores this one.
    command(&flag, &format!("{flag} --driver-mode=cl"), "hides arguments");
    command("\"command\": \"", "\"command\": \"ccache ", "a compiler that is not the corpus's");

    // An object that no listed command wrote.
    let stray = m.side.layout().build.join("CMakeFiles/stray.o");
    fs::write(&stray, "").unwrap();
    assert_part(&verify().unwrap_err(), "no listed compile command writes");
    fs::remove_file(&stray).unwrap();
    verify().unwrap();

    for path in frozen.files.keys().chain([&PathBuf::from(&frozen.vfs)]) {
        assert!(fs::metadata(path).unwrap().permissions().readonly(), "{}", path.display());
        let before = read(path.clone());
        tamper(path, "// other\n");
        assert_part(&verify().unwrap_err(), "does not have the bytes the migration wrote");
        tamper(path, &before);
        verify().unwrap();
    }
}

/// WP-586 §3: the check runs again after a build, so what the build itself did
/// to a sealed copy is found.
#[test]
fn a_build_that_changes_a_frozen_file_is_an_error() {
    let m = Migrated::new();
    let mut run = m.run();
    run.tools.make = m.patch.with_file_name("make");
    script(&run.tools.make, "rm ../tmp/frozen/build/include/tiny.inc");
    let _reaper = m.reaper(&run);
    let side = m.prepare(&run).unwrap();
    fs::create_dir(m.side.layout().build).unwrap();
    fs::write(m.side.layout().database(), "[]").unwrap();
    let error = side.build("tiny", &BTreeSet::new()).err().unwrap();
    assert_part(&error, "cannot resolve");
}

/// WP-586 §3: the configured commands are checked before anything is built.
#[test]
fn a_project_that_drops_the_overlay_is_an_error() {
    let m = Migrated::new();
    m.write("src/extra.cmake", "set(CMAKE_CXX_FLAGS \"\")\n");
    let run = m.run();
    let _reaper = m.reaper(&run);
    let side = m.prepare(&run).unwrap();
    assert_part(&side.configure().err().unwrap(), "not exactly one VFS overlay");
}

/// WP-586 §3: every hunk of the migration's patch applies at its own lines, to
/// the recorded files and to no other, and gives the recorded bytes.
#[test]
fn a_patch_that_is_not_the_recorded_change_is_an_error() {
    let m = Migrated::new();
    let recorded = "is not the change the migration recorded";
    // Partial: one of the two files.
    assert_part(&m.refused(&PATCH[..PATCH.find("--- src/").unwrap()]), recorded);
    assert_part(&m.refused(&PATCH[PATCH.find("--- src/").unwrap()..]), recorded);
    // A further file, inside the list and after it.
    let more = "--- src/main.cpp\n+++ src/main.cpp\n@@ -1 +1 @@\n-a\n+b\n";
    assert_part(&m.refused(&format!("{PATCH}{more}")), "it changes a further file");
    assert_part(&m.refused(&format!("{more}{PATCH}")), recorded);
    assert_part(&m.refused(&PATCH.replace("+++ src/expected.h", "+++ src/main.cpp")), recorded);
    // A hunk that applies elsewhere, or with other context.
    let offset = PATCH.replace("@@ -1,3 +1,3 @@", "@@ -2,3 +2,3 @@");
    assert_part(&m.refused(&offset), "does not apply exactly");
    let fuzz = PATCH.replace(" // two", " // 2");
    assert_part(&m.refused(&fuzz), "applying the migration's final.patch");
    // Other bytes than the overlay's, in a generated file and in a source.
    for text in [PATCH.replace("VALUE 2", "VALUE 3"), PATCH.replace("EXPECTED 2", "EXPECTED 3")] {
        assert_part(&m.refused(&text), "does not have the bytes the migration wrote");
    }
    // A corpus file that is not what the migration read.
    m.write(SOURCE, "// new\n#define EXPECTED 1\n");
    assert_part(&m.refused(PATCH), "is not the file the migration read");
    m.write(SOURCE, "#define EXPECTED 1\n");
    m.write(UNCHANGED, "#define FIXED 2\n");
    assert_part(&m.refused(PATCH), "is not the file the migration read");
}

/// WP-586 §3: a companion patch applies exactly too.
#[test]
fn a_companion_patch_applies_exactly_or_is_an_error() {
    let m = Migrated::new();
    let run = m.run();
    let _reaper = m.reaper(&run);
    let side = m.prepare(&run).unwrap();
    let patch = m.patch.with_file_name("companion.patch");
    let text = "--- check.c\n+++ check.c\n@@ -7 +7 @@\n-int check(void) { return 0; }\n\
                +int check(void) { return 0 * 1; }\n";
    fs::write(&patch, text.replace("@@ -7 +7 @@", "@@ -5 +5 @@")).unwrap();
    assert_part(&side.apply(&patch, 2, "a companion").unwrap_err(), "does not apply exactly");
    let side = m.prepare(&run).unwrap();
    fs::write(&patch, text).unwrap();
    side.apply(&patch, 2, "a companion").unwrap();
    assert!(fs::read_to_string(m.side.file("src/check.c")).unwrap().contains("0 * 1"));
}

/// WP-586 §3: nothing of an earlier run is in the build, and a build tree that
/// is there before the frozen files are is refused.
#[test]
fn nothing_of_an_earlier_build_survives() {
    let m = Migrated::new();
    let run = m.run();
    let _reaper = m.reaper(&run);
    for stale in ["build/CMakeFiles/old.o", "tmp/frozen/build/include/tiny.inc", "src/old.h"] {
        let stale = m.side.file(stale);
        fs::create_dir_all(stale.parent().unwrap()).unwrap();
        fs::write(&stale, "old").unwrap();
    }
    let side = m.prepare(&run).unwrap();
    for stale in ["build", "src/old.h"] {
        assert!(!m.side.file(stale).exists(), "{stale}");
    }
    drop(side);
    run.copy(&m.side).unwrap();
    fs::create_dir_all(m.side.layout().build).unwrap();
    let error = Frozen::apply(&run, &m.side, &m.patch, &m.generated).err().unwrap();
    assert_part(&error, "exists before the migrated build");
}

/// WP-586 §3: the overlay's paths are the build's, so none is behind a link.
#[test]
fn a_side_behind_a_link_is_an_error() {
    let mut m = Migrated::new();
    let real = m.side.dir.parent().unwrap().to_owned();
    let link = real.with_file_name("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    m.side = Side { dir: link.join("migrated") };
    let run = m.run();
    let _reaper = m.reaper(&run);
    assert_part(&m.prepare(&run).err().unwrap(), "through a symbolic link");
}

/// WP-586 §3: a compiler without the overlay flag is refused before anything is
/// copied, by what it says it is and not by its name.
#[test]
fn a_compiler_that_is_not_clang_is_refused() {
    let m = Migrated::new();
    let other = m.patch.with_file_name("clang-other");
    refuses_compiler(&m, &other, "echo 'cc (GCC) 14.2.0'");
}

/// WP-586 §3: a compiler whose `--version` fails is refused, whatever it prints.
#[test]
fn a_compiler_that_cannot_say_its_version_is_refused() {
    let m = Migrated::new();
    refuses_compiler(&m, &m.patch.with_file_name("broken"), "echo clang version 19; exit 1");
}

/// With the shell script `text` as either compiler nothing is copied.
#[track_caller]
fn refuses_compiler(m: &Migrated, script: &Path, text: &str) {
    self::script(script, text);
    for c in [true, false] {
        let mut run = m.run();
        *(if c { &mut run.tools.cc } else { &mut run.tools.cxx }) = script.to_owned();
        assert_part(&m.copy_and_apply(&run).err().unwrap(), "is not clang");
        assert!(!m.side.dir.exists());
    }
}

/// WP-586 §3: an overlay path that the environment variable or a `CMake` flag
/// cannot carry is refused before anything is copied. Clang splits the variable
/// at a space.
#[test]
fn an_overlay_path_that_clang_or_cmake_would_split_is_an_error() {
    let mut m = Migrated::new();
    let work = m.side.dir.parent().unwrap().to_owned();
    for bad in ["a b", "a;b", "$x", "\"", "\\"] {
        m.side = Side { dir: work.join(bad) };
        let run = m.run();
        let error = m.copy_and_apply(&run).err().unwrap();
        assert_part(&error, &format!("{bad}/tmp/frozen/overlay.json` has a space or another"));
        assert!(!m.side.dir.exists());
    }
}

/// WP-586 §3: a file the overlay leaves as it is needs no hunk in the patch.
#[test]
fn an_unchanged_overlay_file_needs_no_hunk() {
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

/// WP-586 §3: a write outside the sources and the owned generated files.
#[test]
fn a_change_outside_the_target_is_an_error() {
    let mut m = Migrated::new();
    m.generated.inputs.remove(GENERATED);
    assert_part(
        &m.refused(PATCH),
        &format!("the migration writes {}", m.shared.dir.join(GENERATED).display()),
    );
    m.generated.overlay = None;
    assert_part(&m.refused(PATCH), "the migration wrote no overlay");
}

/// WP-586 §3: the patch's file headers are read by the hunks' line counts: a
/// changed C++ line can look like a header.
#[test]
fn patch_headers_are_read_by_the_hunks_line_counts() {
    let check = |text: &str| check_headers(text.as_bytes(), ["src/a.h"].into_iter());
    let head = "--- src/a.h\n+++ src/a.h\n";
    check(&format!("{head}@@ -1 +1 @@\n--- n;\n+++ n;\n")).unwrap();
    check(&format!("{head}@@ -1 +0,0 @@\n-x\n\\ No newline at end of file\n")).unwrap();
    for bad in [
        format!("{head}@@ -1 +1 @@\n--- n;\n"),
        format!("{head}@@ -1 +1 @@ int f()\n-a\n+b\n"),
        format!("{head}@@ -1 +1 @@\n-a\n+b\n+c\n"),
        format!("{head}@@ -1,x +1 @@\n-a\n+b\n"),
    ] {
        assert!(check(&bad).is_err(), "{bad}");
    }
    check_headers(b"--- src/a b.h\t\n+++ src/a b.h\t\n", ["src/a b.h"].into_iter()).unwrap();
}
