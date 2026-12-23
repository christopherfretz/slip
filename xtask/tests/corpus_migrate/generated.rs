//! The generated headers a registry target owns
//! (`spec/landed/harness/WP-586.md`): the `generated` key of
//! `bench/targets.toml`, its audit against what the units read, the split
//! census and the build with the migrated copies.

use std::os::unix::ffi::OsStringExt;

use super::*;

/// Replaces every run of 64 hexadecimal digits in `text` by `<id>`: the
/// fixture's ids are made from its temporary paths.
fn mask_ids(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(|c: char| c.is_ascii_hexdigit()) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest.find(|c: char| !c.is_ascii_hexdigit()).unwrap_or(rest.len());
        out.push_str(if end == 64 { "<id>" } else { &rest[..end] });
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// `value` with what a clock, a memory reading or the checkout decides
/// replaced by `*`.
fn mask_measured(value: &mut Value) {
    // `cache`: the baseline's key names the stub tools by their place in this
    // run's scratch directory.
    const MEASURED: [&str; 12] = [
        "wall_ns",
        "wall_s",
        "peak_rss",
        "peak_rss_max",
        "peak_rss_sum",
        "max_rss_kb",
        "cpu_s",
        "date",
        "commit",
        "kiln_pin",
        "slip_digest",
        "cache",
    ];
    match value {
        Value::Object(fields) => {
            for (key, v) in fields {
                if MEASURED.contains(&key.as_str()) {
                    *v = Value::Str("*".to_owned());
                } else {
                    mask_measured(v);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(mask_measured),
        _ => {}
    }
}

fn files_under(dir: &Path, prefix: &str, out: &mut Vec<String>) {
    let mut entries: Vec<_> = fs::read_dir(dir).unwrap().map(|e| e.unwrap()).collect::<Vec<_>>();
    entries.sort_by_key(fs::DirEntry::file_name);
    for e in entries {
        let name = format!("{prefix}/{}", e.file_name().to_string_lossy());
        if e.file_type().unwrap().is_dir() {
            files_under(&e.path(), &name, out);
        } else {
            out.push(name);
        }
    }
}

/// Everything a kept run of `target` did that the harness decides: the
/// command lines of `slip`, `cp`, `patch`, `chmod`, `cmake` and `make`, the
/// kept directories' files, the result documents, the history line and the
/// names of the end line's fields.
fn keyless_record(target: &str) -> String {
    let fx = target_fixture();
    set_fixture_moved_above_90(&fx);
    let patch =
        "--- tests_T1.txt\n+++ tests_T1.txt\n@@ -1,2 +1,2 @@\n a passed\n-b passed\n+b passed\n";
    let env = tests_fixture(&fx, patch, "");
    let calls = fx.stage.join("tool-calls");
    for tool in ["cp", "patch", "chmod"] {
        let real = std::env::split_paths(&std::env::var_os("PATH").unwrap())
            .map(|d| d.join(tool))
            .find(|p| p.is_file())
            .unwrap();
        common::write_executable(
            &fx.stage.join("tests-bin").join(tool),
            format!(
                "#!/bin/sh\necho \"{tool} $*\" >> {}\nexec {} \"$@\"\n",
                calls.display(),
                real.display()
            ),
        )
        .unwrap();
    }
    let opts = RunOptions { keep: true, ..target_options(&fx, target) };
    let (r, transcript) = tests_run(&fx, &env, &opts);
    assert!(matches!(r, Ok(true)), "{r:?}\n{transcript}");

    let mut text = String::new();
    let mut section = |name: &str, body: &str| {
        let _ = write!(text, "== {name}\n{}\n", body.trim_end());
    };
    section("slip", &fs::read_to_string(fx.stage.join("slip-args")).unwrap());
    section("tools", &fs::read_to_string(&calls).unwrap());
    section("cmake", &fs::read_to_string(fx.stage.join("cmake-calls")).unwrap());
    let make = fs::read_to_string(fx.stage.join("make-calls")).unwrap();
    let make: Vec<&str> = make.lines().map(|l| l.split(" MAKEFLAGS=").next().unwrap()).collect();
    section("make", &make.join("\n"));
    let work = transcript
        .lines()
        .filter_map(|l| l.strip_prefix("kept "))
        .find(|p| Path::new(p).join("final.patch").is_file())
        .unwrap()
        .to_owned();
    let mut files = Vec::new();
    files_under(Path::new(&work), "<work>", &mut files);
    files_under(&fx.repo.join("target/corpus-targets").join(target), "<sides>", &mut files);
    // The filtered store's own bookkeeping is the store's, not the harness's.
    files.retain(|f| !f.starts_with("<work>/migrate-store/") && !f.contains("/verify-store/"));
    section("files", &files.join("\n"));
    for name in [format!("{target}.json"), format!("{target}.tests.json")] {
        let result = fx.repo.join("bench/results/targets").join(&name);
        if result.is_file() {
            let mut doc = read_json(&result);
            mask_measured(&mut doc);
            section(&name, &json::write_pretty(&doc).unwrap());
        }
    }
    let history = fs::read_to_string(fx.repo.join(format!("curves/{target}.jsonl"))).unwrap();
    let mut point = json::parse(history.trim_end().as_bytes()).unwrap();
    mask_measured(&mut point);
    section("history", &json::write_pretty(&point).unwrap());
    let line = transcript.lines().find(|l| l.starts_with("target=")).unwrap();
    let names: Vec<&str> = line.split(' ').map(|f| f.split('=').next().unwrap()).collect();
    section("end line", &names.join(" "));

    let root = fx.repo.parent().unwrap().display().to_string();
    let clang = fx.clangxx.display().to_string();
    mask_ids(&text.replace(&work, "<work>").replace(&root, "<root>").replace(&clang, "<clang++>"))
}

/// A target without the `generated` key runs the command lines, writes the
/// files and reports the fields recorded in the golden, which was written by
/// the harness before the key existed: for a target without tests and for
/// one with two test binaries.
#[test]
fn a_target_without_the_key_runs_and_reports_as_before_the_key() {
    for target in ["mini-all.child", "mini-tests"] {
        let actual = keyless_record(target);
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/golden/corpus_migrate")
            .join(format!("keyless-{target}.txt"));
        if std::env::var_os("SLIP_BLESS").is_some() {
            fs::write(&path, &actual).unwrap();
        }
        let expected = fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{}: {e}; SLIP_BLESS=1 writes it", path.display()));
        assert!(
            actual == expected,
            "{target}: the run differs from {}:\n{}",
            path.display(),
            expected
                .lines()
                .zip(actual.lines())
                .filter(|(e, a)| e != a)
                .take(20)
                .flat_map(|(e, a)| ["- ", e, "\n+ ", a, "\n"])
                .collect::<String>()
        );
    }
}

/// A `CMake` corpus whose build writes files the target owns: one by configure,
/// two by one rule with a tool of the build, one by a rule that copies it. A
/// header that configure writes is not owned (`readonly`). The migrated sources
/// compile only with the owned files migrated too. The runs of all targets share
/// it, and none changes it.
struct RealCorpus {
    fx: Fixture,
    layout: Layout,
    probes: Arc<ProbeCache>,
}

const TABLE: &str = "build/include/gen/table.inc";
const CONFIG: &str = "build/include/ro/config.h";
/// The owned files the migration changes.
const REWRITTEN: [&str; 3] = ["build/include/gen/made.cpp", "build/include/gen/made.inc", TABLE];
const REAL_TARGETS: &str = "[own]\ncorpus = \"gen\"\nfrom = \"legacy\"\nto = \"acme\"\n\
     owned = [\"src\"]\nreadonly = [\"src/dep\", \"build/include/ro\"]\nrebuilt = [\"build\"]\n\
     generated = [\"build/include/gen\"]\ngenerated_stages = [{ build = [\"gen_tool\"] }]\n\
     tier = \"manual\"\nstate = \"planned\"\n";
const BOTH_TESTS: &str = "tests = [\"T1\", \"T2\"]\n";
/// The children of `own`, by name and further keys.
const CHILDREN: [(&str, &str); 11] = [
    ("child", ""),
    ("tests", BOTH_TESTS),
    ("gxx", BOTH_TESTS),
    ("partial-patch", ""),
    ("inexact-patch", BOTH_TESTS),
    ("failed-fold", ""),
    ("unstaged", "generated_stages = []\n"),
    ("rerun", ""),
    ("late", BOTH_TESTS),
    ("late-closure", "tests = [\"T1\"]\nclosure_targets = [\"T2\"]\n"),
    (
        "patched",
        "tests = [\"T1\", \"T2\"]\n[[own.patched.patch]]\npath = \"bench/offset.patch\"\n\
         why = \"w\"\nuntil = \"u\"\n",
    ),
];
/// What a run does with the files the real `slip` wrote, by the target's name.
const TAMPER: [(&str, &str, &str); 3] = [
    // The changes of the generated files go, or no longer apply as they are.
    ("own.partial-patch", "final.patch", "/^--- build/,/^--- src/{/^--- src/!d}"),
    ("own.inexact-patch", "final.patch", "/^--- build/,/^--- src/s/^ class Entry/ class  Entry/"),
    (
        "own.failed-fold",
        "summary.json",
        "s/\"stop_reason\": *\"refusal_free\"/\"stop_reason\": \"fold_error\"/",
    ),
];

/// The build. What `project()` would find out about the compiler by compiling is
/// given. `T1` links objects of compiles that no listed command shows
/// (`dep/parts.sh`), and `T2` is compiled through a launcher that drops a flag.
/// The directory of a side, by the target's name, chooses the compiler and what
/// goes wrong.
const LISTS: &str = r#"cmake_minimum_required(VERSION 3.16)
set(B ${CMAKE_BINARY_DIR})
set(CMAKE_CXX_COMPILER_ID_RUN 1)
set(CMAKE_CXX_COMPILER_ID Clang)
set(CMAKE_CXX_COMPILER_FORCED 1)
if(B MATCHES "/own[.]gxx/migrated/")
  find_program(GXX g++ REQUIRED)
  set(CMAKE_CXX_COMPILER ${GXX})
  set(CMAKE_CXX_COMPILER_ID GNU)
endif()
project(gen CXX)
configure_file(tools/table.in include/gen/table.inc COPYONLY)
configure_file(tools/config.in include/ro/config.h @ONLY)
set(dep ${CMAKE_SOURCE_DIR}/dep)
include_directories(${B}/include ${CMAKE_SOURCE_DIR})
add_executable(gen_tool tools/gen.cpp)
set(gen ${B}/include/gen)
add_custom_command(OUTPUT ${gen}/made.inc ${gen}/made.cpp
  COMMAND gen_tool ${gen}/made.inc ${gen}/made.cpp DEPENDS gen_tool)
add_custom_command(OUTPUT ${gen}/copied.inc DEPENDS tools/copied.in
  COMMAND ${CMAKE_COMMAND} -E copy ${CMAKE_SOURCE_DIR}/tools/copied.in ${gen}/copied.inc)
add_custom_command(OUTPUT ${B}/derived.txt DEPENDS ${gen}/made.inc
  COMMAND ${CMAKE_COMMAND} -E copy ${gen}/made.inc ${B}/derived.txt)
add_custom_target(headers
  DEPENDS ${gen}/made.inc ${gen}/made.cpp ${gen}/copied.inc ${B}/derived.txt)
add_library(Lib STATIC lib/a.cpp)
add_dependencies(Lib headers)
foreach(t T1 T2)
  add_executable(${t} lib/${t}.cpp)
  target_link_libraries(${t} Lib)
endforeach()
add_custom_command(OUTPUT libparts.a
  COMMAND sh ${dep}/parts.sh ${CMAKE_CXX_COMPILER} ${CMAKE_CXX_COMPILER_ID} ${B})
add_custom_target(parts DEPENDS libparts.a)
add_dependencies(parts headers)
add_dependencies(T1 parts)
target_link_libraries(T1 ${B}/libparts.a)
set_property(TARGET T2 PROPERTY RULE_LAUNCH_COMPILE "sh ${dep}/launch.sh")
if(B MATCHES "/migrated/")
  target_compile_definitions(T2 PRIVATE DROPPED)
endif()
if(B MATCHES "/own[.]late")
  add_custom_command(TARGET T2 POST_BUILD COMMAND gen_tool ${gen}/made.inc ${gen}/made.cpp)
endif()
if(B MATCHES "/own[.]rerun/")
  file(WRITE ${B}/again.in "")
  configure_file(${B}/again.in again.out)
  add_custom_command(TARGET gen_tool POST_BUILD
    COMMAND ${CMAKE_COMMAND} -E sleep 0.1 COMMAND ${CMAKE_COMMAND} -E touch ${B}/again.in)
endif()
"#;

/// The sources and generators, by name.
const FILES: [(&str, &str); 15] = [
    ("CMakeLists.txt", LISTS),
    (
        "tools/table.in",
        "#ifndef TABLE_INC\n#define TABLE_INC\nnamespace legacy {\n\
         class Entry {\npublic:\n  int value() const { return 3; }\n\
         \x20 template <class T> int pick(T) const { return 0; }\n};\n\
         template <> inline int Entry::pick<int>(int) const { return 1; }\n\
         int defined_elsewhere();\n\
         inline int first() { return Entry().value(); }\n}\n#endif\n",
    ),
    (
        "tools/config.in",
        "#ifndef CONFIG_H\n#define CONFIG_H\n#define CONFIG 1\n\
         #define BUILD_DIR \"@CMAKE_BINARY_DIR@\"\n#endif\n",
    ),
    ("tools/copied.in", "#ifndef COPIED\n#define COPIED 1\n#endif\n"),
    (
        "tools/gen.cpp",
        r##"extern "C" void *fopen(const char *, const char *);
extern "C" int fputs(const char *, void *);
extern "C" int fclose(void *);
static int put(const char *path, const char *text) {
  void *f = fopen(path, "w");
  return !f || fputs(text, f) < 0 || fclose(f);
}
int main(int, char **argv) {
  return put(argv[1], "#ifndef MADE_INC\n#define MADE_INC\nnamespace legacy {\n"
                      "class Kind {\npublic:\n  int id() const { return 2; }\n};\n"
                      "int made();\n}\n#endif\n") ||
         put(argv[2], "namespace legacy {\nint made() { return Kind().id(); }\n}\n");
}
"##,
    ),
    (
        "lib/a.h",
        "#ifndef A_H\n#define A_H\n#include \"gen/table.inc\"\n#include \"lib/linked.h\"\n\
         #include \"gen/copied.inc\"\n#include \"gen/made.inc\"\n\
         namespace legacy {\nint total(const Entry &e);\n}\n#endif\n",
    ),
    (
        "lib/a.cpp",
        "#include \"lib/a.h\"\n#include \"gen/made.cpp\"\n\
         namespace legacy {\nint defined_elsewhere() { return 1; }\n\
         namespace {\nstruct Local {\n  template <class T> int pick(T) { return 0; }\n};\n\
         template <> int Local::pick<int>(int) { return 1; }\n}\n\
         int total(const Entry &e) {\n\
         \x20 return e.value() + first() + CONFIG + e.pick(1) + Local().pick(1) +\n\
         \x20        defined_elsewhere() + made() + COPIED;\n}\n}\n",
    ),
    (
        "lib/T1.cpp",
        "#include \"dep/report.h\"\n#include \"dep/parts.h\"\n#include \"lib/a.h\"\n\
         int main(int argc, char **argv) {\n\
         \x20 bool ok = legacy::total(legacy::Entry()) == 13;\n\
         \x20 return report(argc, argv, ok && parts_say(name<legacy::Entry, legacy::Kind>()));\n}\n",
    ),
    (
        "lib/T2.cpp",
        "#include \"dep/report.h\"\n#include \"lib/a.h\"\n\
         int main(int argc, char **argv) {\n\
         \x20 return report(argc, argv, legacy::total(legacy::Entry()) == 13);\n}\n",
    ),
    // A test binary's report, in gtest's form.
    (
        "dep/report.h",
        "#ifndef REPORT_H\n#define REPORT_H\nextern \"C\" int printf(const char *, ...);\n\
         extern \"C\" void *freopen(const char *, const char *, void *);\n\
         extern \"C\" void *stdout;\n#ifdef DROPPED\n#error the launcher drops this flag\n#endif\n\
         inline int report(int argc, char **argv, bool ok) {\n\
         \x20 for (int i = 1; i < argc; ++i) {\n\
         \x20   const char *want = \"--gtest_output=json:\", *arg = argv[i];\n\
         \x20   while (*want && *want == *arg) ++want, ++arg;\n\
         \x20   if (!*want) freopen(arg, \"w\", stdout);\n  }\n\
         \x20 printf(\"{\\\"testsuites\\\": [{\\\"name\\\": \\\"S\\\", \\\"testsuite\\\": [\"\n\
         \x20        \"{\\\"name\\\": \\\"t\\\", \\\"status\\\": \\\"RUN\\\", \"\n\
         \x20        \"\\\"result\\\": \\\"COMPLETED\\\"%s}]}]}\",\n\
         \x20        ok ? \"\" : \", \\\"failures\\\": [{\\\"failure\\\": \\\"x\\\"}]\");\n\
         \x20 return ok ? 0 : 1;\n}\n#endif\n",
    ),
    // Each part says which `Entry` and which `Kind` its compile read: the
    // generators' or the migrated ones. Either compiles, so only the test's
    // result tells.
    (
        "dep/parts.h",
        r"#ifndef PARTS_H
#define PARTS_H
template <class A, class B> const char *name() { return __PRETTY_FUNCTION__; }
#ifdef __clang__
#define PARTS(X) X(plain) X(by_link) X(ivfs) X(vfs) X(cc1_ivfs) X(remapped)
#else
#define PARTS(X) X(plain) X(by_link)
#endif
#define DECLARE(part) const char *part();
PARTS(DECLARE)
inline bool same(const char *a, const char *b) {
  while (*a && *a == *b) ++a, ++b;
  return *a == *b;
}
inline bool parts_say(const char *names) {
#define SAYS(part) && same(part(), names)
  return true PARTS(SAYS);
}
#endif
",
    ),
    (
        "dep/part.txt",
        "#include \"gen/table.inc\"\n#include \"gen/made.inc\"\n\
         namespace legacy {}\nnamespace acme {}\n\
         using namespace legacy;\nusing namespace acme;\n\
         template <class A, class B> const char *name() { return __PRETTY_FUNCTION__; }\n\
         const char *PART() { return name<Entry, Kind>(); }\n",
    ),
    // `gen/alias.inc` is a name of the table that only the compiler's options know.
    ("dep/alias.txt", "#include \"gen/alias.inc\"\n#include \"part.txt\"\n"),
    // Compiles whose objects have other names and are gone after it.
    (
        "dep/parts.sh",
        r#"set -e
cxx=$1 id=$2 b=$3 dep=$(dirname "$0")
table=$b/include/gen/table.inc alias=$b/include/gen/alias.inc
part() {
  name=$1 text=$2
  shift 2
  "$cxx" "$@" "-I$b/include" "-DPART=$name" -x c++ -c "$dep/$text" -o "$name.obj"
}
part plain part.txt
mkdir -p by_link
ln -sfn "$b/include/gen" by_link/gen
part by_link part.txt "-I$b/by_link"
if [ "$id" = Clang ]; then
  echo "{\"version\": 0, \"roots\": [{\"type\": \"file\", \"name\": \"$alias\"," \
    "\"external-contents\": \"$table\"}]}" > alias.json
  part ivfs alias.txt -ivfsoverlay alias.json
  part vfs alias.txt -vfsoverlay alias.json
  part cc1_ivfs alias.txt -Xclang -ivfsoverlay -Xclang alias.json
  part remapped alias.txt -Xclang -remap-file -Xclang "$alias;$table"
fi
ar rcs libparts.a *.obj
rm *.obj
"#,
    ),
    (
        "dep/launch.sh",
        "for a; do\n  shift\n  [ \"$a\" = -DDROPPED ] || set -- \"$@\" \"$a\"\ndone\nexec \"$@\"\n",
    ),
];

impl RealCorpus {
    fn new() -> Self {
        let (clangxx, _) = find_clangxx();
        let driver = clangxx.file_name().unwrap().to_str().unwrap();
        let fx = Fixture::new("wp586-real");
        let layout = Layout::new(&fx.root.join("corpora"), "gen");
        for (name, text) in FILES {
            fx.write(&format!("corpora/gen/src/{name}"), text);
        }
        // The units reach the read-only header through a link.
        std::os::unix::fs::symlink(
            "../../build/include/ro/config.h",
            layout.src.join("lib/linked.h"),
        )
        .unwrap();
        // With it the baseline is kept for the next run.
        fs::write(layout.fetch_stamp(), "gen\n").unwrap();
        fx.write("kiln/scripts/oss/projects.toml", &KILN_ROWS.replace("mini", "gen"));
        fx.write(
            "bench/corpora.toml",
            &format!(
                "[gen]\nkiln = \"gen_project\"\ncxx_std = 17\nbuild_type = \"Debug\"\n\
                 c_compiler = \"{}\"\ncxx_compiler = \"{driver}\"\nconfigure = []\n\
                 generate = [\"Lib\"]\n",
                driver.replace("++", ""),
            ),
        );
        let mut registry = REAL_TARGETS.to_owned();
        for (name, keys) in CHILDREN {
            let _ = write!(
                registry,
                "[own.{name}]\nbase = \"own\"\ntier = \"manual\"\nstate = \"planned\"\n{keys}"
            );
        }
        fx.write("bench/targets.toml", &registry);
        // Fits, but two lines above where it says.
        fx.write(
            "bench/offset.patch",
            "--- lib/a.h\n+++ lib/a.h\n@@ -3,4 +3,5 @@\n #ifndef A_H\n #define A_H\n+// more\n \
             #include \"gen/table.inc\"\n #include \"lib/linked.h\"\n",
        );
        let status = std::process::Command::new("cmake")
            .args(["-G", "Unix Makefiles", "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON", "-S"])
            .arg(&layout.src)
            .arg("-B")
            .arg(&layout.build)
            .arg(format!("-DCMAKE_CXX_COMPILER={}", clangxx.display()))
            .output()
            .unwrap();
        assert!(status.status.success(), "{status:?}");
        let made = std::process::Command::new("make")
            .arg("headers")
            .current_dir(&layout.build)
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
        let probes = Arc::new(ProbeCache::new(&clangxx).unwrap());
        Self { fx, layout, probes }
    }

    /// The real `slip` for `target`. A migration that an earlier run made of the
    /// same input is copied, not made again: the targets differ after it.
    fn slip(&self, target: &str) -> PathBuf {
        let slip = self.fx.root.join(format!("slip-{target}"));
        let mut tamper = String::new();
        for (_, file, script) in TAMPER.iter().filter(|(t, ..)| *t == target) {
            let _ = writeln!(tamper, "sed -i '{script}' \"$work/{file}\"");
        }
        let text = r#"#!/bin/sh
[ "$1" = migrate ] || exec SLIP "$@"
for a; do
  case "$prev" in --patch) work=${a%/*};; --db) db=$a;; esac
  prev=$a
done
key=$(printf '%s\n' "$@" | sed "s|$work|<work>|g" | cat - "$db" | cksum | tr ' ' -)
made=MADE/$key
if [ ! -d "$made" ]; then
  mkdir -p "$made/work"
  SLIP "$@" > "$made/out"
  echo $? > "$made/exit"
  (cd "$work" && cp -a $(ls | grep -v compile_commands) "$made/work")
else
  cp -a "$made/work/." "$work"
fi
"#;
        let text = text
            .replace("SLIP", &ci_support::host_slip_exe().display().to_string())
            .replace("MADE", &self.fx.root.join("made").display().to_string());
        common::write_executable(
            &slip,
            format!("{text}{tamper}cat \"$made/out\"\nexit \"$(cat \"$made/exit\")\"\n"),
        )
        .unwrap();
        slip
    }

    fn run(&self, target: &str) -> (Result<bool, Failure>, String) {
        let env = Env {
            corpus_dir: Some(self.fx.root.join("corpora").into()),
            target_dir: None,
            path: std::env::var_os("PATH"),
            probe_cache: Some(Arc::clone(&self.probes)),
        };
        let opts = RunOptions {
            target: target.to_owned(),
            slip: Some(self.slip(target)),
            history_dir: Some(PathBuf::from("curves")),
            keep: true,
            ..RunOptions::default()
        };
        let mut out = Vec::new();
        let r = targets::run(&self.fx.root, &opts, &env, &mut out);
        (r, String::from_utf8_lossy(&out).into_owned())
    }
}

/// WP-586 §2-§4: a target without tests that inherits its list, and one with two
/// test binaries and no `closure_targets`, each with a read-only generated header
/// beside the owned ones. The build writes none of the owned files, whatever
/// makes them, and every compile that opens a file at its owned path, also by
/// another name for that path, reads the frozen bytes: the tests say so. §5 has
/// the exceptions. The same with g++ for the migrated side.
fn a_target_with_generated_files_migrates_and_builds_them(corpus: &RealCorpus) {
    for target in ["own.child", "own.tests", "own.gxx"] {
        let (r, transcript) = corpus.run(target);
        assert!(matches!(r, Ok(true)), "{r:?}\n{transcript}");
        // The classes `Entry` and `Kind`, `first` and `made`; `total`, `Local` and
        // the function that the table declares and `a.cpp` defines. The
        // specializations are no units.
        for part in [
            "generated: 4 owned file(s) read by the units\n  build/include/gen/copied.inc\n  \
             build/include/gen/made.cpp (rewritten)\n  build/include/gen/made.inc (rewritten)\n  \
             build/include/gen/table.inc (rewritten)\n",
            "migrated: 4 generated file(s) frozen, 3 rewritten\n",
            "migrated: 1 frozen file(s) placed over configure's, 3 for rules of the build\n",
            "migrated: stage 1, `make gen_tool`: ok",
            " moved_generated=100.0%(4/4) ",
            " moved_hand_written=100.0%(3/3) ",
            " declared_in_both=1 ",
            " generated_rewritten=3/4 ",
        ] {
            assert!(transcript.contains(part), "no{part}in {transcript}");
        }
        let doc = read_json(&targets::result_path(&corpus.fx.root, target));
        let inventory =
            json::write_pretty(get_field(&doc, "generated_inventory").unwrap()).unwrap();
        assert!(inventory.contains(TABLE) && !inventory.contains("config.h"), "{inventory}");
        let census = get_field(&doc, "generated_census").unwrap();
        let movers = |part| get_u64(get_field(census, part).unwrap(), "movers").unwrap();
        assert_eq!((movers("generated"), movers("hand_written"), movers("total")), (4, 3, 7));
        let history =
            fs::read_to_string(corpus.fx.root.join(format!("curves/{target}.jsonl"))).unwrap();
        assert!(history.contains("\"generated_census\""), "{history}");
        // The migrated files are at their paths, and the corpus keeps its own.
        let migrated = corpus.fx.root.join("target/corpus-targets").join(target).join("migrated");
        let read = |path: PathBuf| fs::read_to_string(path).unwrap();
        for name in REWRITTEN {
            assert!(read(migrated.join(name)).contains("namespace acme"), "{name}");
            assert!(!read(corpus.layout.dir.join(name)).contains("namespace acme"), "{name}");
        }
        // A rule of the build that reads a migrated file.
        if target != "own.child" {
            assert_eq!(read(migrated.join("build/derived.txt")), read(migrated.join(REWRITTEN[1])));
        }
        // The build writes the read-only header for itself.
        let build = |dir: &Path| format!("#define BUILD_DIR \"{}\"", dir.join("build").display());
        assert!(read(migrated.join(CONFIG)).contains(&build(&migrated)));
        assert!(read(corpus.layout.dir.join(CONFIG)).contains(&build(&corpus.layout.dir)));
        let commands = read(migrated.join("build/compile_commands.json"));
        assert_eq!(commands.contains("/g++ "), target == "own.gxx", "{commands}");
        the_maps_have_real_paths(corpus, &transcript);
    }
}

/// WP-586 §2: the audit compares the paths of the maps as they are. They are real
/// paths, though the units read the read-only header through a link.
fn the_maps_have_real_paths(corpus: &RealCorpus, transcript: &str) {
    let work = transcript
        .lines()
        .filter_map(|l| l.strip_prefix("kept "))
        .map(PathBuf::from)
        .find(|dir| dir.join("migrate-store").is_dir())
        .unwrap();
    let doc = read_json(&work.join("summary.json"));
    let plan = Digest::from_hex(get_field(&doc, "plan").and_then(Value::as_str).unwrap()).unwrap();
    let store = Store::open(&work.join("migrate-store"), Access::Shared).unwrap();
    let plan_bytes = store.read_plan(&plan).unwrap().unwrap();
    for o in Plan::from_bytes(&plan_bytes).unwrap().observers {
        let shard = store.read_shard(&plan, Phase::Map, 0, &o.id).unwrap().unwrap();
        let inputs = slip_model::Shard::from_bytes(&shard).unwrap().inputs.unwrap();
        let paths: Vec<_> =
            inputs.iter().map(|f| PathBuf::from(OsString::from_vec(f.path.clone()))).collect();
        // The generator includes nothing.
        if !paths.contains(&corpus.layout.src.join("tools/gen.cpp")) {
            assert!(paths.contains(&corpus.layout.build.join("include/ro/config.h")), "{paths:?}");
        }
        for path in paths {
            assert_eq!(fs::canonicalize(&path).unwrap(), path);
        }
    }
}

/// The run of `target` ends with an error that has `part`.
#[track_caller]
fn fails(corpus: &RealCorpus, target: &str, part: &str) {
    fails_with(corpus, target, &[part]);
}

#[track_caller]
fn fails_with(corpus: &RealCorpus, target: &str, parts: &[&str]) {
    let (r, transcript) = corpus.run(target);
    let Err(Failure::Error(error)) = r else { panic!("{target}: {r:?}\n{transcript}") };
    for part in parts {
        assert!(error.contains(part), "{target}: no `{part}` in {error}\n{transcript}");
    }
}

/// WP-586 §3: a target with tests and one without refuse a patch that is not
/// the recorded change or does not apply at its own lines.
fn a_run_whose_patch_does_not_apply_exactly_fails(corpus: &RealCorpus) {
    fails(corpus, "own.partial-patch", "is not the change the migration recorded");
    fails(corpus, "own.inexact-patch", "applying the migration's");
}

/// WP-586 §3: a companion patch that fits only at an offset.
fn a_companion_patch_at_an_offset_fails_the_run(corpus: &RealCorpus) {
    fails(corpus, "own.patched", "companion patch bench/offset.patch does not apply exactly");
}

/// WP-586 §3: without its stage the tool is newer than the files it writes.
fn a_target_without_its_stage_fails(corpus: &RealCorpus) {
    let parts = ["frozen-changed: build/include/gen/made.cpp (", "(found after the build of T1)"];
    fails_with(corpus, "own.unstaged", &parts);
}

/// WP-586 §3: configure runs again inside a build and writes its own file.
fn a_configure_step_inside_the_build_fails(corpus: &RealCorpus) {
    let parts = ["frozen-changed: build/include/gen/table.inc (", "(found after the build of T1)"];
    fails_with(corpus, "own.rerun", &parts);
}

/// WP-586 §3: a generator that runs only in the build of the second binary, or
/// only in that of a closure target. The error names the build.
fn a_generator_in_a_later_build_fails(corpus: &RealCorpus) {
    for target in ["own.late", "own.late-closure"] {
        fails_with(corpus, target, &["frozen-changed: ", "(found after the build of T2)"]);
    }
}

/// WP-586 §4: after a failed fold no unit has a side, so the census is null; the
/// files the units read are still audited and listed.
fn a_failed_fold_has_an_inventory_and_no_census(corpus: &RealCorpus) {
    let (r, transcript) = corpus.run("own.failed-fold");
    assert!(!matches!(r, Ok(true)), "{transcript}");
    let line = transcript.lines().find(|l| l.starts_with("target=")).unwrap();
    for part in [" moved_generated=- ", " declared_in_both=- ", " generated_rewritten=3/4 "] {
        assert!(line.contains(part), "no{part}in {line}");
    }
    let doc = read_json(&targets::result_path(&corpus.fx.root, "own.failed-fold"));
    assert_eq!(get_field(&doc, "generated_census"), Some(&Value::Null));
}

/// Whole runs with the real `slip`, `cmake`, clang and g++. They share one corpus, one
/// baseline and one migration of each selection, which cost far more than what
/// each run is about; so they are the cases of one test, which names those that
/// fail.
#[test]
fn whole_runs_of_targets_with_generated_files() {
    let corpus = RealCorpus::new();
    let mut failed = Vec::new();
    macro_rules! cases {
        ($($case:ident)*) => {$(
            let case = std::panic::AssertUnwindSafe(|| $case(&corpus));
            if std::panic::catch_unwind(case).is_err() {
                failed.push(stringify!($case));
            }
        )*};
    }
    cases! {
        a_target_with_generated_files_migrates_and_builds_them
        a_run_whose_patch_does_not_apply_exactly_fails
        a_companion_patch_at_an_offset_fails_the_run
        a_target_without_its_stage_fails
        a_configure_step_inside_the_build_fails
        a_generator_in_a_later_build_fails
        a_failed_fold_has_an_inventory_and_no_census
    }
    assert!(failed.is_empty(), "failed cases: {}", failed.join(", "));
}
