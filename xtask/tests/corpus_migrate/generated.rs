//! The generated headers a registry target owns
//! (`spec/landed/harness/WP-586.md`): the `generated` key of
//! `bench/targets.toml`, its audit against what the units read, the split
//! census and the frozen build.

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

/// A `CMake` corpus whose configure step writes two headers: one the target
/// owns, one it does not (`readonly`). The migrated sources compile only with
/// the owned one migrated too.
struct RealCorpus {
    fx: Fixture,
    layout: Layout,
    slip: PathBuf,
}

const TABLE: &str = "build/include/gen/table.inc";
const REAL_TARGETS: &str = "[own]\ncorpus = \"gen\"\nfrom = \"legacy\"\nto = \"acme\"\n\
     owned = [\"src\"]\nreadonly = [\"src/dep\", \"build/include/ro\"]\nrebuilt = [\"build\"]\n\
     generated = [\"build/include/gen/table.inc\"]\ntier = \"manual\"\nstate = \"planned\"\n\
     [own.child]\nbase = \"own\"\ntier = \"manual\"\nstate = \"planned\"\n\
     [own.dir]\nbase = \"own\"\ntier = \"manual\"\nstate = \"planned\"\n\
     generated = [\"build/include/gen\"]\n\
     [own.tests]\nbase = \"own\"\ntier = \"manual\"\nstate = \"planned\"\n\
     tests = [\"T1\", \"T2\"]\n\
     [own.forgets]\nbase = \"own\"\ntier = \"manual\"\nstate = \"planned\"\n\
     readonly = [\"src/dep\"]\n";

impl RealCorpus {
    fn new() -> Self {
        let (clangxx, _) = find_clangxx();
        let clang = clangxx.file_name().unwrap().to_str().unwrap().replace("++", "");
        let fx = Fixture::new("wp586-real");
        let layout = Layout::new(&fx.root.join("corpora"), "gen");
        let put = |path: PathBuf, text: &str| {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        let src = |name: &str, text: &str| put(layout.src.join(name), text);
        src(
            "CMakeLists.txt",
            "cmake_minimum_required(VERSION 3.16)\nproject(gen CXX)\n\
             configure_file(tools/table.in include/gen/table.inc COPYONLY)\n\
             configure_file(tools/config.in include/ro/config.h COPYONLY)\n\
             include_directories(${CMAKE_BINARY_DIR}/include ${CMAKE_SOURCE_DIR})\n\
             add_library(Lib STATIC lib/a.cpp)\n\
             foreach(t T1 T2)\nadd_executable(${t} lib/${t}.cpp)\n\
             target_link_libraries(${t} Lib)\nendforeach()\n",
        );
        src(
            "tools/table.in",
            "#ifndef TABLE_INC\n#define TABLE_INC\nnamespace legacy {\n\
             class Entry {\npublic:\n  int value() const { return 3; }\n};\n\
             inline int first() { return Entry().value(); }\n}\n#endif\n",
        );
        src("tools/config.in", "#ifndef CONFIG_H\n#define CONFIG_H\n#define CONFIG 1\n#endif\n");
        src(
            "lib/a.h",
            "#ifndef A_H\n#define A_H\n#include \"gen/table.inc\"\n#include \"ro/config.h\"\n\
             namespace legacy {\nint total(const Entry &e);\n}\n#endif\n",
        );
        src(
            "lib/a.cpp",
            "#include \"lib/a.h\"\nnamespace legacy {\n\
             int total(const Entry &e) { return e.value() + first() + CONFIG; }\n}\n",
        );
        // A test binary's report, in gtest's form.
        src(
            "dep/report.h",
            "#ifndef REPORT_H\n#define REPORT_H\nextern \"C\" int printf(const char *, ...);\n\
             extern \"C\" void *freopen(const char *, const char *, void *);\n\
             extern \"C\" void *stdout;\n\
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
        );
        for t in ["T1", "T2"] {
            src(
                &format!("lib/{t}.cpp"),
                "#include \"dep/report.h\"\n#include \"lib/a.h\"\n\
                 int main(int argc, char **argv) {\n\
                 \x20 return report(argc, argv, legacy::total(legacy::Entry()) == 7);\n}\n",
            );
        }
        put(fx.root.join("kiln/scripts/oss/projects.toml"), &KILN_ROWS.replace("mini", "gen"));
        put(
            fx.root.join("bench/corpora.toml"),
            &format!(
                "[gen]\nkiln = \"gen_project\"\ncxx_std = 17\nbuild_type = \"Debug\"\n\
                 c_compiler = \"{clang}\"\ncxx_compiler = \"{}\"\nconfigure = []\n\
                 generate = [\"Lib\"]\n",
                clangxx.file_name().unwrap().to_str().unwrap()
            ),
        );
        put(fx.root.join("bench/targets.toml"), REAL_TARGETS);
        let status = std::process::Command::new("cmake")
            .args(["-G", "Unix Makefiles", "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON", "-S"])
            .arg(&layout.src)
            .arg("-B")
            .arg(&layout.build)
            .arg(format!("-DCMAKE_CXX_COMPILER={}", clangxx.display()))
            .output()
            .unwrap();
        assert!(status.status.success(), "{status:?}");

        // The real `slip`; the sed scripts `tamper--patch` and `tamper--summary`,
        // if there, then edit its files.
        let slip = fx.root.join("slip");
        common::write_executable(
            &slip,
            format!(
                "#!/bin/sh\n{} \"$@\"\nrc=$?\nprev=\n[ \"$1\" = migrate ] && for a; do\n\
                 case \"$prev\" in --patch|--summary)\n\
                 [ -e {root}/tamper$prev ] && sed -i -f {root}/tamper$prev \"$a\" ;;\n\
                 esac\nprev=$a\ndone\nexit $rc\n",
                ci_support::host_slip_exe().display(),
                root = fx.root.display()
            ),
        )
        .unwrap();
        Self { fx, layout, slip }
    }

    fn run(&self, target: &str) -> (Result<bool, Failure>, String) {
        let env = Env {
            corpus_dir: Some(self.fx.root.join("corpora").into()),
            target_dir: None,
            path: std::env::var_os("PATH"),
            probe_cache: None,
        };
        let opts = RunOptions {
            target: target.to_owned(),
            slip: Some(self.slip.clone()),
            history_dir: Some(PathBuf::from("curves")),
            keep: true,
            ..RunOptions::default()
        };
        let mut out = Vec::new();
        let r = targets::run(&self.fx.root, &opts, &env, &mut out);
        (r, String::from_utf8_lossy(&out).into_owned())
    }

    fn passes(&self, target: &str) -> String {
        let (r, transcript) = self.run(target);
        assert!(matches!(r, Ok(true)), "{r:?}\n{transcript}");
        for part in [
            "generated: 1 owned file(s) read by the units\n  build/include/gen/table.inc (rewritten)\n",
            "migrated: 1 generated file(s) frozen, 1 rewritten\n",
        ] {
            assert!(transcript.contains(part), "no {part}\n{transcript}");
        }
        // The migrated build wrote its own file again and did not compile it.
        let migrated = self.fx.root.join("target/corpus-targets").join(target).join("migrated");
        let read = |path: PathBuf| fs::read_to_string(path).unwrap();
        let generator = read(self.layout.src.join("tools/table.in"));
        assert_eq!(read(migrated.join(TABLE)), generator);
        assert_eq!(read(self.layout.dir.join(TABLE)), generator);
        assert!(read(migrated.join("tmp/frozen").join(TABLE)).contains("namespace acme"));
        transcript
    }
}

/// WP-586 §2-§4 with the real `slip`, `cmake` and clang: a target without tests
/// that inherits its list, and one with two test binaries and no
/// `closure_targets`, each with a read-only generated header beside the owned
/// one. The regenerated header would not compile with the migrated sources.
#[test]
fn a_target_with_a_generated_header_migrates_and_builds_it() {
    let corpus = RealCorpus::new();
    for target in ["own.child", "own.tests"] {
        let transcript = corpus.passes(target);
        let line = transcript.lines().find(|l| l.starts_with("target=")).unwrap();
        // The class and the function of the table; `total` of the sources.
        for part in [
            " moved_generated=100.0%(2/2) ",
            " moved_hand_written=100.0%(1/1) ",
            " declared_in_both=0 ",
            " generated_rewritten=1/1 ",
        ] {
            assert!(line.contains(part), "no{part}in {line}");
        }
        let doc = read_json(&targets::result_path(&corpus.fx.root, target));
        let inventory =
            json::write_pretty(get_field(&doc, "generated_inventory").unwrap()).unwrap();
        assert!(inventory.contains(TABLE) && !inventory.contains("config.h"), "{inventory}");
        let census = get_field(&doc, "generated_census").unwrap();
        let movers = |part| get_u64(get_field(census, part).unwrap(), "movers").unwrap();
        assert_eq!(movers("generated") + movers("hand_written"), movers("total"));
        assert!(movers("generated") >= 2 && movers("hand_written") >= 1, "{census:?}");
        let history =
            fs::read_to_string(corpus.fx.root.join(format!("curves/{target}.jsonl"))).unwrap();
        assert!(history.contains("\"generated_census\""), "{history}");
    }
}

/// WP-586 §2: a directory owns what the units read under it, and the run prints
/// the files.
#[test]
fn a_target_can_own_a_generated_directory() {
    RealCorpus::new().passes("own.dir");
}

/// WP-586 §2: the run fails when the units read a generated file that neither
/// `generated` nor `readonly` covers.
#[test]
fn a_run_that_reads_an_unlisted_generated_file_fails() {
    let (r, transcript) = RealCorpus::new().run("own.forgets");
    let Err(Failure::Error(error)) = r else { panic!("{r:?}\n{transcript}") };
    assert!(error.contains("build/include/ro/config.h (read by "), "{error}");
    assert!(error.contains("it is neither in `generated` nor read-only"), "{error}");
}

/// WP-586 §3: a target with tests and one without refuse a patch that is not
/// the recorded change or does not apply at its own lines.
#[test]
fn a_run_whose_patch_does_not_apply_exactly_fails() {
    let corpus = RealCorpus::new();
    let first = "/^--- build/,/^--- src/";
    for (target, tamper, error) in [
        (
            "own.child",
            format!("{first}{{/^--- src/!d}}"),
            "is not the change the migration recorded",
        ),
        ("own.tests", format!("{first}s/^ class Entry/ class  Entry/"), "applying the migration's"),
    ] {
        fs::write(corpus.fx.root.join("tamper--patch"), tamper).unwrap();
        let (r, transcript) = corpus.run(target);
        assert!(!matches!(r, Ok(true)), "{transcript}");
        let doc = |name: String| {
            fs::read_to_string(corpus.fx.root.join("bench/results/targets").join(name))
                .unwrap_or_default()
        };
        let said = format!("{r:?}{transcript}{}", doc(format!("{target}.tests.json")));
        assert!(said.contains(error), "{target}: no {error}\n{said}");
    }
}

/// WP-586 §4: after a failed fold no unit has a side, so the census is null; the
/// files the units read are still audited and listed.
#[test]
fn a_failed_fold_has_an_inventory_and_no_census() {
    let corpus = RealCorpus::new();
    fs::write(
        corpus.fx.root.join("tamper--summary"),
        "s/\"stop_reason\": *\"refusal_free\"/\"stop_reason\": \"fold_error\"/\n",
    )
    .unwrap();
    let (r, transcript) = corpus.run("own.child");
    assert!(!matches!(r, Ok(true)), "{transcript}");
    let line = transcript.lines().find(|l| l.starts_with("target=")).unwrap();
    for part in [" moved_generated=- ", " declared_in_both=- ", " generated_rewritten=1/1 "] {
        assert!(line.contains(part), "no{part}in {line}");
    }
    let doc = read_json(&targets::result_path(&corpus.fx.root, "own.child"));
    assert_eq!(get_field(&doc, "generated_census"), Some(&Value::Null));
}

#[path = "zz_generated_reads.rs"]
mod zz_generated_reads;
