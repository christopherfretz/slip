use slip_model::overlay::OverlayFile;

#[path = "../../../../tests/common/executable.rs"]
mod executable;
#[allow(dead_code, reason = "only proc::tool is used by executable publication")]
#[path = "../../../../tests/common/oracle.rs"]
mod oracle;
#[allow(dead_code, reason = "only proc::tool is used by executable publication")]
#[path = "../../../../tests/common/proc.rs"]
mod proc;

use super::*;
use crate::case_scratch::Scratch;
use crate::corpus::build_env::Jobserver;
use crate::corpus::generated::tests::{content, corpus, scratch};
use crate::corpus::support_tests::{DEFAULT_TEST_TIMEOUT, Reaper, Tools};
use crate::corpus::{Corpus, Layout};

/// Written by a rule of the build, and rewritten by the migration.
const MADE: &str = "build/include/made.inc";
/// Written by configure, and rewritten by the migration.
const GENERATED: &str = "build/include/tiny.inc";
/// Written by the rule of `made.inc` too, and by the migration not changed.
const UNCHANGED: &str = "build/lib/llvm-config/also.h";
const SOURCE: &str = "src/expected.h";
const PATCH: &str = "--- build/include/made.inc\n+++ build/include/made.inc\n\
     @@ -1 +1 @@\n-#define MADE 1\n+#define MADE 2\n\
     --- build/include/tiny.inc\n+++ build/include/tiny.inc\n\
     @@ -1,3 +1,3 @@\n // one\n-#define VALUE 1\n+#define VALUE 2\n // two\n\
     --- src/expected.h\n+++ src/expected.h\n@@ -1 +1 @@\n-#define EXPECTED 1\n+#define EXPECTED 2\n";

/// Configure, as a shell script in the build directory: what it writes, and an
/// empty codemodel.
const CONFIGURE: &str = r#"mkdir -p include lib/llvm-config .cmake/api/v1/reply
echo '#error regenerated tiny' > include/tiny.inc
cp ../src/Makefile Makefile
echo '[]' > compile_commands.json
echo '{"reply": {"codemodel-v2": {"jsonFile": "m.json"}}}' > .cmake/api/v1/reply/index-1.json
echo '{"configurations": [{"targets": []}]}' > .cmake/api/v1/reply/m.json
[ ! -f ../src/configure.sh ] || . ../src/configure.sh"#;

/// A tool that the build makes writes two files in one call; the rules are what
/// `CMake` writes for that. The tool is built from a file of configure's. `tiny` is
/// the image: what a compile would read. `extra.mk` has a test's own rules.
const MAKEFILE: &str = r"tiny: include/made.inc include/tiny.inc lib/llvm-config/also.h
	cat $^ > $@
include/made.inc: lib/llvm-config/also.h
	touch $@
lib/llvm-config/also.h: tool
	sh ./tool
tool: ../src/tool.sh include/tiny.inc
	cp ../src/tool.sh $@
-include ../src/extra.mk
";
const TOOL: &str = "echo '#error regenerated made' > include/made.inc\n\
     echo '#error regenerated also' > lib/llvm-config/also.h\n";

/// A corpus whose migration changed two generated files and one source.
struct Migrated {
    _scratch: Scratch,
    row: Corpus,
    shared: Layout,
    side: Side,
    patch: PathBuf,
    generated: GeneratedRun,
    stages: Vec<Stage>,
}

fn stage_of(build: &[&str], files: Option<&[&str]>) -> Stage {
    let strings = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect();
    Stage { build: strings(build), files: files.map(strings) }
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
        let (made, fixed) = ("#define MADE 1\n", "#define FIXED 1\n");
        write(MADE, made);
        write(GENERATED, include);
        write(UNCHANGED, fixed);
        write(SOURCE, source);
        write("src/Makefile", MAKEFILE);
        write("src/tool.sh", TOOL);
        write("src/check.c", "int check(void) { return 0; }\n");
        let file = |name: &str, text: &str| OverlayFile {
            path: shared.dir.join(name).into_os_string().into_encoded_bytes(),
            pre: content(text.as_bytes()),
            post: content(text.replace(" 1\n", " 2\n").as_bytes()),
            spans: Vec::new(),
        };
        let overlay = Overlay {
            edits: Digest([1; 32]),
            files: vec![file(MADE, made), file(GENERATED, include), file(SOURCE, source)],
            spellings: Vec::new(),
            heads: Vec::new(),
            spelling_roles: Vec::new(),
            residue: Vec::new(),
        };
        let generated = GeneratedRun {
            root: shared.dir.clone(),
            inputs: [(MADE, made), (GENERATED, include), (UNCHANGED, fixed)]
                .map(|(name, text)| (name.to_owned(), content_digest(text.as_bytes())))
                .into(),
            overlay: Some(overlay),
            rewritten: vec![MADE.to_owned(), GENERATED.to_owned()],
            blobs: BTreeSet::new(),
        };
        let patch = scratch.path().join("final.patch");
        fs::write(&patch, PATCH).unwrap();
        let work = scratch.path().join("work");
        fs::create_dir(&work).unwrap();
        let side = Side { dir: work.join("migrated") };
        let stages = vec![stage_of(&["tool"], None)];
        Self { row: corpus("tiny"), shared, side, patch, generated, stages, _scratch: scratch }
    }

    fn write(&self, name: &str, text: &str) {
        fs::write(self.shared.dir.join(name), text).unwrap();
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.side.file(name)).unwrap()
    }

    /// A run whose `cmake` is [`CONFIGURE`]; no test here needs a compiler.
    fn run(&self) -> Run<'_> {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let tool = |name| crate::corpus::find_tool(name, Some(&path)).unwrap();
        let cmake = self.patch.with_file_name("cmake");
        script(&cmake, CONFIGURE);
        let tools = Tools {
            cmake,
            make: tool("make"),
            patch: tool("patch"),
            cp: tool("cp"),
            chmod: tool("chmod"),
            time: tool("time"),
            cc: tool("false"),
            cxx: tool("false"),
        };
        Run {
            corpus: &self.row,
            shared: self.shared.clone(),
            tools,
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

    fn prepare<'a>(&'a self, run: &'a Run<'a>) -> Result<MigratedSide<'a>, String> {
        MigratedSide::copy_and_apply(
            run,
            &self.side,
            &self.patch,
            Some(&self.generated),
            &self.stages,
            &mut Vec::new(),
        )
    }

    /// The error of the build's preparation with the patch `text`.
    fn refused(&self, text: &str) -> String {
        fs::write(&self.patch, text).unwrap();
        let run = self.run();
        let _reaper = self.reaper(&run);
        self.prepare(&run).err().unwrap_or_else(|| panic!("accepted the patch\n{text}"))
    }

    /// Runs `steps` on the migrated side, all of it anew.
    fn build<T>(
        &self,
        run: &Run<'_>,
        steps: impl FnOnce(&Builds<'_>) -> Result<T, String>,
    ) -> Result<T, String> {
        let _reaper = self.reaper(run);
        self.prepare(run)?.build(&mut Vec::new(), |builds, _, _| steps(builds))
    }

    /// The error of a migrated side whose build is `make tiny`.
    fn fails(&self) -> String {
        self.build(&self.run(), |b| b.build("tiny", &BTreeSet::new()))
            .expect_err("the build passed")
    }

    /// Runs the build with a test's own `rules`: it passes, and each object, which
    /// holds the value of `MADE` that its compile read, has the one given.
    #[track_caller]
    fn passes_with_objects(&self, rules: &str, objects: &[(&str, &str)]) {
        self.write("src/extra.mk", rules);
        self.write(
            "src/v.cpp",
            "#include \"made.inc\"\n#define TEXT(x) #x\n#define SHOW(x) TEXT(x)\n\
             extern const char got[] = \"is \" SHOW(MADE);\n",
        );
        self.build(&self.run(), |builds| {
            for (object, expected) in objects {
                let built = builds.build(object, &BTreeSet::new())?;
                assert!(built.ok, "{object}: {:?}", built.failures);
                let bytes = fs::read(self.side.file("build").join(object)).unwrap();
                assert!(
                    bytes.windows(expected.len()).any(|w| w == expected.as_bytes()),
                    "{object} has not the value `{expected}`"
                );
            }
            Ok(())
        })
        .unwrap();
    }
}

#[track_caller]
fn assert_part(error: &str, part: &str) {
    assert!(error.contains(part), "no `{part}` in: {error}");
}

/// Writes the shell script `path` through the atomic executable-fixture
/// publisher so concurrent forking tests cannot hold a writable descriptor on
/// the script (`ETXTBSY`).
fn script(path: &Path, text: &str) {
    executable::write_executable(path, format!("#!/bin/sh\n{text}\n")).unwrap();
}

const IMAGE: &str = "#define MADE 2\n// one\n#define VALUE 2\n// two\n#define FIXED 1\n";

/// WP-586 §3: the build reads the migrated files at their own paths, and no rule
/// of one runs. What configure wrote keeps its time; the others have one time,
/// not older than the tool.
#[test]
fn the_migrated_build_reads_the_frozen_files_at_their_own_paths() {
    let m = Migrated::new();
    // The corpus may have read-only files, and patch says more about one, unless
    // root runs it.
    for name in [GENERATED, SOURCE] {
        seal(&m.shared.dir.join(name)).unwrap();
    }
    // Configure's file as old as a stage's results would like it.
    m.write("src/configure.sh", "touch -d '2020-02-02 02:02:02.123456789 UTC' include/tiny.inc\n");
    let run = m.run();
    let _reaper = m.reaper(&run);
    let mut out = Vec::new();
    let side = m.prepare(&run).unwrap();
    let sealed = |file: PathBuf| fs::metadata(file).unwrap().permissions().readonly();
    // A companion patch may change the source.
    assert!(!sealed(m.side.file(SOURCE)));
    for name in [MADE, GENERATED, UNCHANGED] {
        assert!(sealed(stage(&m.side).join(name)), "{name}");
    }
    let time = |name: &str| Stamp::of(&m.side.file(name)).unwrap().mtime;
    side.build(&mut out, |builds, _, _| {
        let built = builds.build("tiny", &BTreeSet::new())?;
        assert!(built.ok, "{:?}", built.failures);
        assert_eq!(m.read("build/tiny"), IMAGE);
        assert_eq!(m.read(SOURCE), "#define EXPECTED 2\n");
        assert_eq!(time(GENERATED), (1_580_608_922, 123_456_789));
        assert_eq!(time(MADE), time(UNCHANGED));
        assert!(time(MADE) >= time("build/tool"));
        Ok(())
    })
    .unwrap();
    let out = String::from_utf8(out).unwrap();
    assert_part(&out, "migrated: 1 frozen file(s) placed over configure's, 2 for rules of");
    assert_part(&out, "migrated: stage 1, `make tool`: ok");
    // The corpus keeps its own.
    let shared = |name: &str| fs::read_to_string(m.shared.dir.join(name)).unwrap();
    assert_eq!(shared(SOURCE), "#define EXPECTED 1\n");
    assert_eq!(shared(MADE), "#define MADE 1\n");
}

/// WP-586 §3: what an ordinary step can do to a frozen file or to a migrated
/// source, undone or not, is an error, whatever bytes are there after it. Each
/// recipe runs in one `make` of its own.
#[test]
fn a_step_that_touches_a_frozen_file_is_an_error() {
    const F: &str = "include/made.inc";
    let put_back = "echo other > g && cat g > tiny";
    let cases = [
        ("same_bytes", format!("cat {F} > k; cat k > {F}"), MADE, "mtime, ctime"),
        ("touched", format!("touch {F}"), MADE, "mtime, ctime"),
        ("unlinked", format!("cp {F} k; rm {F}; cp k {F}"), MADE, "ctime"),
        ("replaced", format!("cp {F} k; mv k {F}"), MADE, "inode, mtime, ctime"),
        ("in_place", format!("cat {F} > k; {put_back}; cat g > {F}; cat k > {F}"), MADE, "ctime"),
        ("cp_p", format!("cp -p {F} k; {put_back}; cat g > {F}; cp -p k {F}"), MADE, "(ctime)"),
        ("moved", format!("mv {F} k; {put_back}; cp g {F}; mv k {F}"), MADE, "(ctime)"),
        ("hard_link", format!("ln {F} k; {put_back}; mv g {F}; mv k {F}"), MADE, "(ctime)"),
        ("not_rewritten", "touch lib/llvm-config/also.h".to_owned(), UNCHANGED, "ctime"),
        ("configured", "touch include/tiny.inc".to_owned(), GENERATED, "ctime"),
        ("source", "chmod u+w ../src/expected.h".to_owned(), SOURCE, "(ctime)"),
        ("a_link", format!("mv {F} k; ln -s ../k {F}"), MADE, "inode"),
        ("removed", format!("rm {F}; false"), MADE, ""),
        ("no_directory", "rm -r include; touch include".to_owned(), MADE, ""),
    ];
    let m = Migrated::new();
    let mut rules = String::new();
    for (name, recipe, ..) in &cases {
        let _ = std::fmt::Write::write_fmt(&mut rules, format_args!("{name}:\n\t{recipe}\n"));
    }
    m.write("src/extra.mk", &rules);
    let run = m.run();
    let _reaper = m.reaper(&run);
    let MigratedSide { frozen, .. } = m.prepare(&run).unwrap();
    let mut frozen = frozen.unwrap();
    run.seal(&m.side).unwrap();
    frozen.prepare(&run, &m.side, &mut Vec::new()).unwrap();
    let mut builds = Builds { run: &run, side: &m.side, frozen: Some(frozen) };
    for (name, _, file, fields) in &cases {
        builds.step("nothing", || Ok(())).unwrap();
        let error = builds.build(name, &BTreeSet::new()).err().unwrap_or_else(|| panic!("{name}"));
        let code = if fields.is_empty() { "frozen-missing" } else { "frozen-changed" };
        assert_part(&error, &format!("{code}: {file}"));
        assert_part(&error, fields);
        assert_part(&error, &format!("(found after the build of {name})"));
        let frozen = builds.frozen.as_mut().unwrap();
        if *name == "no_directory" {
            fs::remove_file(m.side.file("build/include")).unwrap();
            frozen.put(&m.side, GENERATED, SystemTime::now()).unwrap();
        }
        if *file == SOURCE {
            frozen.enter_sources(&m.side).unwrap();
        } else {
            frozen.put_now(&m.side, &[(*file).to_owned()].into()).unwrap();
        }
    }
}

/// WP-586 §5, the known limit of the ledger: a step that moves a DIRECTORY above
/// a frozen file away and back, and compiles in between, is not seen, and
/// neither is one that puts a link in its place. The object has the other value.
#[test]
fn known_limit_a_directory_moved_away_and_back_is_not_seen() {
    let m = Migrated::new();
    let mut rules = String::new();
    for cc in ["clang++-19", "g++"] {
        let compile = format!("{cc} -Iinclude -c ../src/v.cpp -o $@");
        let _ = std::fmt::Write::write_fmt(
            &mut rules,
            format_args!(
                "{cc}.plain.o:\n\t{compile}\n\
                 {cc}.dir.o:\n\tmv include k && mkdir include && echo '#define MADE \"other\"' > \
                 include/made.inc && {compile} && rm -r include && mv k include\n\
                 {cc}.link.o:\n\tmv include k && mkdir o && echo '#define MADE \"other\"' > \
                 o/made.inc && ln -s o include && {compile} && rm -r include o && mv k include\n"
            ),
        );
    }
    m.passes_with_objects(
        &rules,
        &[
            ("clang++-19.plain.o", "is 2"),
            ("clang++-19.dir.o", "is \"other\""),
            ("clang++-19.link.o", "is \"other\""),
            ("g++.plain.o", "is 2"),
            ("g++.dir.o", "is \"other\""),
            ("g++.link.o", "is \"other\""),
        ],
    );
}

/// WP-586 §5, the other known limit of the ledger: an option that leads the
/// OWNED name to another file is not seen, and options are not refused. The
/// object has the other value.
#[test]
fn known_limit_an_option_over_the_owned_name_is_not_seen() {
    let options = [
        ("plain.o", ""),
        ("ivfs.o", "-ivfsoverlay other.json"),
        ("vfs.o", "-vfsoverlay other.json"),
        ("cc1.o", "-Xclang -ivfsoverlay -Xclang other.json"),
        ("remap.o", "-Xclang -remap-file -Xclang 'include/made.inc;other.inc'"),
    ];
    let mut rules = "other:\n\techo '#define MADE 3' > other.inc\n\techo '{\"version\": 0, \
                     \"roots\": [{\"type\": \"file\", \"name\": \"$(CURDIR)/include/made.inc\", \
                     \"external-contents\": \"$(CURDIR)/other.inc\"}]}' > other.json\n"
        .to_owned();
    for (object, option) in options {
        let _ = std::fmt::Write::write_fmt(
            &mut rules,
            format_args!(
                "{object}: other\n\tclang++-19 {option} -I$(CURDIR)/include -Iinclude \
                 -c ../src/v.cpp -o $@\n"
            ),
        );
    }
    Migrated::new().passes_with_objects(
        &rules,
        &[
            ("plain.o", "is 2"),
            ("ivfs.o", "is 3"),
            ("vfs.o", "is 3"),
            ("cc1.o", "is 3"),
            ("remap.o", "is 3"),
        ],
    );
}

/// WP-586 §3: the ledger is checked after each kind of step, and the error names
/// the step. A change after the last step is found before a result is written.
#[test]
fn every_step_is_checked_and_named() {
    let m = Migrated::new();
    let change = |run: &mut Run<'_>| {
        run.tools.cxx = m.patch.with_file_name("c++");
        script(&run.tools.cxx, "touch include/tiny.inc");
    };
    m.write("src/extra.mk", "none:\n");
    let mut run = m.run();
    change(&mut run);
    let test = m.patch.with_file_name("T");
    script(&test, &format!("touch {}", m.side.file(GENERATED).display()));
    let none = BTreeSet::new();
    let spec = StaticLinkSpec {
        target: "Lib".to_owned(),
        archive: "libLib.a".to_owned(),
        dep_archives: Vec::new(),
        external_libs: Vec::new(),
    };
    let error = m.build(&run, |b| b.link_static_target(&spec, &mut Built::default())).unwrap_err();
    assert_part(&error, "frozen-changed: build/include/tiny.inc (mtime, ctime) (found after the l");
    assert_part(&error, "after the link of Lib)");
    let error = m.build(&run, |b| b.run_tests("T", &test, 1)).err().unwrap();
    assert_part(&error, "(found after the tests of T)");
    let error = m
        .build(&run, |b| {
            b.build("none", &none)?;
            write(&m.side.file(GENERATED), b"late")
        })
        .unwrap_err();
    assert_part(&error, "(found after the last step)");

    m.write("src/extra.mk", "tool: seen\nseen:\n\ttouch include/made.inc\n");
    assert_part(&m.fails(), "(found after stage 1, `make tool`)");
    m.write("src/extra.mk", "");
    m.write("src/configure.sh", "chmod u+w ../src/expected.h; echo >> ../src/expected.h\n");
    let error = m.fails();
    assert_part(&error, "frozen-changed: src/expected.h (size, mtime, ctime) (found after conf");
}

/// WP-586 §3: a change right after a file is placed cannot have its ctime.
#[test]
fn a_step_starts_in_a_later_tick_than_the_ledger_s_newest_entry() {
    let m = Migrated::new();
    let run = m.run();
    let _reaper = m.reaper(&run);
    let mut frozen = m.prepare(&run).unwrap().frozen.unwrap();
    for _ in 0..8 {
        frozen.put(&m.side, MADE, SystemTime::now()).unwrap();
        let newest = Stamp::of(&m.side.file(MADE)).unwrap().ctime;
        frozen
            .step(&m.side, "a step", || {
                let now = frozen.clock.now()?.ctime;
                assert!(now > newest, "{now:?} {newest:?}");
                Ok(())
            })
            .unwrap();
    }
}

/// WP-586 §3: the clock is past the newest of all entries, not of one of them.
#[test]
fn a_step_waits_for_the_newest_of_several_entries() {
    let m = Migrated::new();
    let run = m.run();
    let _reaper = m.reaper(&run);
    let mut frozen = m.prepare(&run).unwrap().frozen.unwrap();
    let names: Vec<String> = frozen.files.keys().cloned().collect();
    assert!(names.len() > 1, "{names:?}");
    for name in &names {
        frozen.put(&m.side, name, SystemTime::now()).unwrap();
    }
    for name in &names {
        let (s, ns) = frozen.clock.now().unwrap().ctime;
        let ahead = ns + 50_000_000;
        let ahead = (s + ahead / 1_000_000_000, ahead % 1_000_000_000);
        let entry = &mut frozen.ledger.entries.get_mut(name).unwrap().0.ctime;
        let real = std::mem::replace(entry, ahead);
        let mut began = None;
        // The entry is not the file's any more, so the step ends in an error.
        let error = frozen
            .step(&m.side, "a step", || {
                began = Some(frozen.clock.now()?.ctime);
                Ok(())
            })
            .unwrap_err();
        assert_part(&error, &format!("frozen-changed: {name} (ctime)"));
        assert!(began.unwrap() > ahead, "{name}: {began:?} {ahead:?}");
        frozen.ledger.entries.get_mut(name).unwrap().0.ctime = real;
    }
}

/// WP-586 §3: a frozen file that cannot be looked at is not one that is as it was.
#[test]
fn a_frozen_file_behind_a_link_to_itself_is_an_error() {
    let m = Migrated::new();
    m.write("src/extra.mk", "t:\n\tmv include k && ln -s include include\n");
    let error = m.build(&m.run(), |b| b.build("t", &BTreeSet::new())).map(|b| b.ok).unwrap_err();
    assert_part(&error, "frozen-changed: ");
    assert_part(&error, "build/include/made.inc (");
    assert_part(&error, "(found after the build of t)");
}

/// WP-586 §3: a tool that a later build makes again runs its generator again.
#[test]
fn a_tool_built_again_runs_its_generator_and_fails() {
    let m = Migrated::new();
    m.write("src/extra.mk", "late: age\n\t$(MAKE) tiny\nage:\n\trm tool\n");
    let error = m
        .build(&m.run(), |b| {
            assert!(b.build("tiny", &BTreeSet::new())?.ok);
            b.build("late", &BTreeSet::new())
        })
        .map(|b| b.ok)
        .unwrap_err();
    assert_part(&error, "frozen-changed: build/include/made.inc (");
    assert_part(&error, "(found after the build of late)");
}

/// WP-586 §3: a wrong `generated_stages` ends in an error, never in a build of
/// other bytes.
#[test]
fn wrong_stages_let_a_generator_run_and_fail() {
    let mut m = Migrated::new();
    let made = "frozen-changed: build/include/made.inc (";
    // No stage: the tool is built after the files were placed.
    m.stages.clear();
    let error = m.fails();
    assert_part(&error, made);
    assert_part(&error, "build/lib/llvm-config/also.h (");
    assert_part(&error, "(found after the build of tiny)");
    // A goal the build does not have.
    m.stages = vec![stage_of(&["no-such-tool"], None)];
    assert_part(&m.fails(), "(found after the build of tiny)");
    // A stage that needs what the generator writes.
    m.stages = vec![stage_of(&["tiny"], None)];
    assert_part(&m.fails(), "(found after stage 1, `make tiny`)");
    // One output of the rule is not named.
    m.stages = vec![stage_of(&["tool"], Some(&[MADE]))];
    assert_part(&m.fails(), "(found after the build of tiny)");
    // The files of configure, and none.
    for files in [GENERATED, "build/lib/llvm-config/none.h"] {
        m.stages = vec![stage_of(&["tool"], Some(&[files]))];
        assert_part(&m.fails(), &format!("`generated_stages`: stage 1 names {files}, and no file"));
    }
}

/// WP-586 §3: a goal that fails is reported, and the stage's other goals are made.
#[test]
fn a_goal_that_fails_does_not_stop_the_others() {
    let mut m = Migrated::new();
    m.stages = vec![stage_of(&["no-such-tool", "tool"], None)];
    let run = m.run();
    let _reaper = m.reaper(&run);
    let mut out = Vec::new();
    let build = |b: &Builds<'_>, _: &Model, _: &mut dyn Write| b.build("tiny", &BTreeSet::new());
    assert!(m.prepare(&run).unwrap().build(&mut out, build).unwrap().ok);
    assert_part(&String::from_utf8(out).unwrap(), "stage 1, `make no-such-tool tool`: FAILED");
}

/// WP-586 §3: two stages, where the second tool is built from what the first
/// writes. The last stage leaves the files of the first alone: with a new time
/// they would make the second tool old.
#[test]
fn a_later_stage_leaves_the_files_of_an_earlier_one_alone() {
    let mut m = Migrated::new();
    m.write(
        "src/Makefile",
        "tiny: include/made.inc include/tiny.inc lib/llvm-config/also.h\n\tcat $^ > $@\n\
         include/made.inc: tool2\n\techo wrong > $@\n\
         tool2: lib/llvm-config/also.h\n\tcp lib/llvm-config/also.h $@\n\
         lib/llvm-config/also.h: tool\n\techo wrong > $@\n\
         tool:\n\ttouch $@\n",
    );
    m.stages = vec![stage_of(&["tool"], Some(&["build/lib"])), stage_of(&["tool2"], None)];
    let run = m.run();
    m.build(&run, |b| {
        assert!(b.build("tiny", &BTreeSet::new())?.ok);
        assert_eq!(m.read("build/tiny"), IMAGE);
        // The second generator's tool read the first one's frozen file.
        assert_eq!(m.read("build/tool2"), "#define FIXED 1\n");
        Ok(())
    })
    .unwrap();
    m.stages.remove(0);
    assert_part(&m.fails(), "(found after stage 1, `make tool2`)");
}

/// WP-586 §3: a file is placed as a new one, so what has an earlier one open
/// writes to that.
#[test]
fn an_earlier_writer_does_not_reach_a_placed_file() {
    let m = Migrated::new();
    let run = m.run();
    let _reaper = m.reaper(&run);
    let mut frozen = m.prepare(&run).unwrap().frozen.unwrap();
    frozen.put(&m.side, MADE, SystemTime::now()).unwrap();
    let mut writer = fs::File::options().write(true).open(m.side.file(MADE)).unwrap();
    frozen.put_now(&m.side, &[MADE.to_owned()].into()).unwrap();
    writer.write_all(b"#define MADE 3\n").unwrap();
    frozen.ledger.verify(&m.side, "a step").unwrap();
    assert_eq!(m.read(MADE), "#define MADE 2\n");
}

/// WP-586 §3: the ledger compares the bytes too, and a file enters it only with
/// the migration's.
#[test]
fn the_ledger_compares_the_bytes() {
    let m = Migrated::new();
    let run = m.run();
    let _reaper = m.reaper(&run);
    let mut frozen = m.prepare(&run).unwrap().frozen.unwrap();
    let error = frozen.ledger.enter(&m.side, SOURCE, Digest([0; 32])).unwrap_err();
    assert_part(&error, "does not have the bytes the migration wrote");
    frozen.enter_sources(&m.side).unwrap();
    frozen.ledger.verify(&m.side, "a step").unwrap();
    frozen.ledger.entries.get_mut(SOURCE).unwrap().1 = Digest([0; 32]);
    let error = frozen.ledger.verify(&m.side, "a step").unwrap_err();
    assert_part(&error, "frozen-changed: src/expected.h (");
}

/// WP-586 §3: a file system whose ctime does not witness a change is refused
/// before configure; the one the tests run on is accepted.
#[test]
fn a_file_system_whose_ctime_does_not_move_is_refused() {
    let scratch = scratch("wp586-witness");
    let mut clock = Clock::new(scratch.path());
    clock.witness().unwrap();
    // The ctime is the mtime: only what sets no time back shows.
    clock.stamp = |path| Stamp::of(path).map(|s| Stamp { ctime: s.mtime, ..s });
    let error = clock.witness().unwrap_err();
    assert!(error.starts_with("witness-failed: on "), "{error}");
    assert!(
        error.ends_with("does not show a move away and back, a write with the mtime set back"),
        "{error}"
    );
    // Only the clock's own file moves.
    clock.stamp = |path| {
        let still = !path.ends_with("clock");
        Stamp::of(path).map(|s| if still { Stamp { ctime: (0, 0), ..s } } else { s })
    };
    assert_part(&clock.witness().unwrap_err(), "does not show a write of the same bytes, a move");
    // The clock stands still.
    clock.stamp = |path| Stamp::of(path).map(|s| Stamp { ctime: (0, 0), ..s });
    clock.patience = Duration::from_millis(5);
    assert_part(&clock.witness().unwrap_err(), "witness-failed: the clock of ");

    let m = Migrated::new();
    m.write("src/configure.sh", "touch ../configured\n");
    let run = m.run();
    let _reaper = m.reaper(&run);
    let mut side = m.prepare(&run).unwrap();
    side.frozen.as_mut().unwrap().clock.stamp =
        |path| Stamp::of(path).map(|s| Stamp { ctime: s.mtime, ..s });
    let error = side.build(&mut Vec::new(), |_, _, _| Ok(())).unwrap_err();
    assert_part(&error, "witness-failed");
    assert!(!m.side.file("configured").exists());
}

/// WP-586 §3: configure leaves a directory where a file belongs.
#[test]
fn a_directory_at_a_file_s_path_is_an_error() {
    let m = Migrated::new();
    m.write("src/configure.sh", "mkdir include/made.inc\n");
    assert_part(&m.fails(), "configure made build/include/made.inc, which is no regular file");
}

/// WP-586 §3: what a companion patch changes is in the ledger as it left it.
#[test]
fn a_companion_patch_s_files_are_in_the_ledger() {
    let m = Migrated::new();
    let run = m.run();
    let _reaper = m.reaper(&run);
    let patch = m.patch.with_file_name("companion.patch");
    let text = "--- check.c\n+++ check.c\n@@ -1 +1 @@\n-int check(void) { return 0; }\n\
                +int check(void) { return 1; }\n\
                --- expected.h\n+++ expected.h\n@@ -1 +1 @@\n-#define EXPECTED 2\n\
                +#define EXPECTED 3\n";
    fs::write(&patch, text).unwrap();
    m.write("src/extra.mk", "again:\n\tchmod u+w ../src/check.c && touch ../src/check.c\n");
    let mut side = m.prepare(&run).unwrap();
    side.apply(&patch, 2, "a companion").unwrap();
    let error = side
        .build(&mut Vec::new(), |b, _, _| {
            assert!(b.build("tiny", &BTreeSet::new())?.ok);
            assert_eq!(m.read(SOURCE), "#define EXPECTED 3\n");
            b.build("again", &BTreeSet::new())
        })
        .err()
        .unwrap();
    assert_part(
        &error,
        "frozen-changed: src/check.c (mtime, ctime) (found after the build of again)",
    );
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
    let mut side = m.prepare(&run).unwrap();
    let patch = m.patch.with_file_name("companion.patch");
    let text = "--- check.c\n+++ check.c\n@@ -1 +1 @@\n-int check(void) { return 0; }\n\
                +int check(void) { return 0 * 1; }\n";
    fs::write(&patch, text.replace("@@ -1 +1 @@", "@@ -2 +2 @@")).unwrap();
    assert_part(&side.apply(&patch, 2, "a companion").unwrap_err(), "does not apply exactly");
    let mut side = m.prepare(&run).unwrap();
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
    let error = Frozen::apply(&run, &m.side, &m.patch, &m.generated, &m.stages).err().unwrap();
    assert_part(&error, "tree-not-fresh: ");
}

/// WP-586 §3: a file has one name in the build, so none is behind a link.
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
