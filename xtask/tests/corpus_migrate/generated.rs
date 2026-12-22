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
        let path = fx.repo.join("bench/results/targets").join(&name);
        if path.is_file() {
            let mut doc = read_json(&path);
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
                .map(|(e, a)| format!("- {e}\n+ {a}\n"))
                .collect::<String>()
        );
    }
}
