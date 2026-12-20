//! WP-491. A pin, a publication freeze and a stable placement question
//! force three distinct bases but two repeats of exactly the same check.
use std::collections::BTreeMap;

use super::*;

fn without_measurements(value: &mut Value) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(without_measurements),
        Value::Object(fields) => {
            fields.retain(|(key, _)| {
                !matches!(
                    key.as_str(),
                    "wall_ns" | "verify_cpu_ns" | "peak_rss_max" | "peak_rss_sum"
                )
            });
            for (_, item) in fields {
                without_measurements(item);
            }
        }
        _ => {}
    }
}

fn files(dir: &Path) -> BTreeMap<OsString, Vec<u8>> {
    fs::read_dir(dir)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            (entry.file_name(), fs::read(entry.path()).unwrap())
        })
        .collect()
}

#[test]
fn wp491_three_round_reuse_preserves_all_outputs_and_reader_tiers() {
    let root = test_root("wp491");
    let src = root.join("src");
    let dep = src.join("dep");
    fs::create_dir_all(&dep).unwrap();
    for (name, text) in [
        (
            "dep/keep.h",
            "#pragma once\nnamespace legacy { inline namespace v1 { int dep_anchor(); } }\n",
        ),
        (
            "bad.cpp",
            "#include \"dep/keep.h\"\nnamespace legacy {\ninline namespace v1 { int dep_anchor(); }\nint local_mover() { return 3; }\n}\n",
        ),
        (
            "dep/impl.h",
            "namespace legacy { template<class T> int CrClass<T>::get() { return 7; } }\n",
        ),
        (
            "rej.cpp",
            "namespace legacy { template<class T> struct CrClass { int get(); }; }\n#include \"dep/impl.h\"\nint cr_caller() { return legacy::CrClass<int>{}.get(); }\n",
        ),
        (
            "placement.h",
            "#ifdef A6_SCOPE\n#define WRAP namespace hidden {\nWRAP\n#undef WRAP\n#define WRAP }\nWRAP\n#endif\nnamespace legacy {\n#if 1\ninline int together() { return 4; }\ninline int guarded() { return 5; }\n#endif\ninline int move() { return 1; }\nnamespace {\nint stay() { return 2; }\nint other() { return 3; }\n}\n}\n",
        ),
        (
            "first.cpp",
            "#define H \"placement.h\"\n#include H\nint first() { return legacy::move() + legacy::together() + legacy::guarded() + legacy::stay() + legacy::other(); }\n",
        ),
    ] {
        fs::write(src.join(name), text).unwrap();
    }
    let policy = root.join("policy");
    fs::write(&policy, "stay legacy::(anonymous namespace)::stay()\nstay legacy::guarded()\n")
        .unwrap();
    let db =
        write_cdb(&src, oracle::oracle().as_command_word(), &["bad.cpp", "first.cpp", "rej.cpp"]);
    let run = |reuse: bool| {
        let dir = root.join(if reuse { "on" } else { "off" });
        fs::create_dir(&dir).unwrap();
        let store = dir.join("store");
        let mut cmd = proc::program(slip_bin());
        cmd.env("SLIP_HARNESS", "1").env_remove("SLIP_MIGRATE_REUSE").args([
            "migrate",
            "run",
            "--from",
            "legacy",
            "--to",
            "acme",
            "-j",
            "1",
            "--closed-world",
            "--placement-assumptions",
        ]);
        if !reuse {
            cmd.env("SLIP_MIGRATE_REUSE", "0");
        }
        for (flag, path) in [
            ("--db", &db),
            ("--owned", &src),
            ("--readonly", &dep),
            ("--policy", &policy),
            ("--store", &store),
            ("--summary", &dir.join("summary")),
            ("--patch", &dir.join("patch")),
            ("--declared", &dir.join("declared")),
            ("--vfs", &dir.join("vfs")),
        ] {
            cmd.arg(flag).arg(path);
        }
        let result = cmd.output().unwrap();
        assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
        let mut summary = json::parse(&fs::read(dir.join("summary")).unwrap()).unwrap();
        assert_eq!(get_u64(&summary, "rounds_run"), Some(3));
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
        let plan = get_str(&summary, "plan").unwrap();
        let shards = store.join("shards").join(plan);
        let all: BTreeMap<_, _> = fs::read_dir(shards)
            .unwrap()
            .map(|entry| {
                let entry = entry.unwrap();
                (entry.file_name(), files(&entry.path()))
            })
            .collect();
        // Include every reader's complete verify shard (verdict, by-outcome
        // evidence and diagnostics), even for the first, rejected image.
        assert_eq!(all.keys().filter(|k| k.to_string_lossy().starts_with("verify.")).count(), 2);
        assert_replay(&store.join("runs").join(plan), reuse);
        without_measurements(&mut summary);
        (
            json::write_compact(&summary).unwrap(),
            fs::read(dir.join("patch")).unwrap(),
            fs::read(dir.join("declared")).unwrap(),
            files(&store.join("edits")),
            files(&store.join("overlays")),
            all,
        )
    };
    assert_eq!(run(false), run(true));
}

fn assert_replay(runs: &Path, reuse: bool) {
    let mut skipped = Vec::new();
    for bytes in files(runs).into_values() {
        let record = RunRecord::from_bytes(&bytes).unwrap();
        for job in record.jobs {
            if job.estimate == 0 && job.wall_ns == 0 {
                assert_eq!(job.cpu_ns, 0);
                assert_eq!(record.run.phase, Phase::Map);
                skipped.push(record.run.round);
            }
        }
    }
    skipped.sort_unstable();
    let check = |round: u64| (1_u64 << 62) + 4 * round + 1;
    let wanted = if reuse {
        vec![check(2), check(2), check(2), check(3), check(3), check(3)]
    } else {
        vec![]
    };
    assert_eq!(skipped, wanted);
}
