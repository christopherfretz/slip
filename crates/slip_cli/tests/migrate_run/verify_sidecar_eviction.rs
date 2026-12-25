use super::*;
use slip_model::{End, Phase, RunRecord};

fn verify_run_had_eviction(store: &Path) -> bool {
    let runs_dir = store.join("runs");
    let Ok(entries) = fs::read_dir(&runs_dir) else { return false };
    for entry in entries.flatten() {
        let Ok(sub) = fs::read_dir(entry.path()) else { continue };
        for file in sub.flatten() {
            let Ok(bytes) = fs::read(file.path()) else { continue };
            let Ok(run) = RunRecord::from_bytes(&bytes) else { continue };
            if run.run.phase == Phase::Verify && run.jobs.iter().any(|j| j.end == End::KilledMemory)
            {
                return true;
            }
        }
    }
    false
}

fn run_eviction_case(pad: &str, mode_name: &str, mode_flag: &str, evict: bool) -> String {
    let mem_name = if evict { "evict" } else { "clean" };
    let header =
        "namespace legacy {\nstruct A { int v = 1; };\ninline int f(A a) { return a.v + 2; }\n}\n";
    let a_cpp =
        "#include \"pad.h\"\n#include \"h.h\"\nint main() { legacy::A a; return legacy::f(a); }\n";
    let z_cpp =
        "#include \"pad.h\"\n#include \"h.h\"\nint other() { legacy::A a; return legacy::f(a); }\n";
    let root = test_root(&format!("sidecar-evict-{mode_name}-{mem_name}"));
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("pad.h"), pad).unwrap();
    fs::write(src.join("h.h"), header).unwrap();
    fs::write(src.join("a.cpp"), a_cpp).unwrap();
    fs::write(src.join("z.cpp"), z_cpp).unwrap();
    let cdb =
        write_cdb_standard(&src, oracle::oracle().as_command_word(), &["a.cpp", "z.cpp"], "c++23");
    let policy = root.join("policy");
    fs::write(&policy, "").unwrap();
    let store = root.join("store");
    let summary_path = root.join("summary.json");
    let patch_path = root.join("final.patch");
    let vfs_path = root.join("vfs.json");

    let mut args = os(&[
        "migrate",
        "run",
        "-j",
        "2",
        "--from",
        "legacy",
        "--to",
        "acme",
        "--judge-rounds",
        "10",
        mode_flag,
    ]);
    if evict {
        args.extend(os(&[
            "--memory",
            "1M",
            "--observer-memory",
            "2G",
            "--estimate-base",
            "1K",
            "--estimate-per-byte",
            "1",
        ]));
    } else {
        args.extend(os(&["--memory", "0"]));
    }
    for (flag, path) in [
        ("--policy", &policy),
        ("--db", &cdb),
        ("--owned", &src),
        ("--store", &store),
        ("--summary", &summary_path),
        ("--relative-to", &src),
        ("--patch", &patch_path),
        ("--vfs", &vfs_path),
    ] {
        args.push(flag.into());
        args.push(path.into());
    }

    // Isolate from any outer jobserver so `-j 2` actually runs two
    // workers concurrently and trips the 1 MiB memory budget.
    let mut cmd = proc::program(slip_bin());
    cmd.args(&args)
        .env_remove("MAKEFLAGS")
        .env_remove("CARGO_MAKEFLAGS")
        .env_remove("SLIP_REQUAL_CENSUS")
        .env("SLIP_HARNESS", "1");
    let out = cmd.output().unwrap();
    let code = out.status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(code, 0, "{mode_name}/{mem_name}: out={stdout}\nerr={stderr}");

    if evict {
        assert!(
            verify_run_had_eviction(&store),
            "{mode_name}/{mem_name}: test must non-vacuously trigger a verify memory eviction"
        );
    }

    let summary = json::parse(&fs::read(&summary_path).unwrap()).unwrap();
    assert_eq!(
        get_str(&summary, "stop_reason"),
        Some("refusal_free"),
        "{mode_name}/{mem_name}: {summary:?}"
    );
    let last_round = rounds_of(&summary).last().unwrap();
    let ladders = get_field(last_round, "site_ladders").unwrap();
    assert_eq!(
        ladders.get("placement_missing").and_then(Value::as_bool),
        Some(false),
        "{mode_name}/{mem_name}: placement sidecar dropped after eviction: {ladders:?}"
    );
    let census = summary.get("stayer_census").unwrap();
    assert_eq!(get_u64(census, "movers"), Some(2), "{mode_name}/{mem_name}: {census:?}");
    assert_eq!(get_u64(census, "stayers"), Some(0), "{mode_name}/{mem_name}: {census:?}");
    assert_eq!(get_u64(census, "unexplained"), Some(0), "{mode_name}/{mem_name}: {census:?}");
    fs::read_to_string(&patch_path).unwrap()
}

/// Deterministic regression test for load-dependent sidecar loss: forcing a
/// memory-pressure eviction (`End::KilledMemory`) during verify in both
/// `--site-ladders` and `--judged-control` (engine) modes must preserve the
/// winning execution's placement and ladder sidecars, yielding an identical
/// patch, `placement_missing == false`, and `unexplained == 0`.
#[test]
fn verify_sidecars_survive_memory_eviction_in_ladders_and_engine() {
    use std::fmt::Write as _;

    // Keep each verify worker running past several memory-sampling intervals in
    // both debug and release builds without pulling in system headers.
    let mut pad = String::from(
        "constexpr int spin(int seed) { int s = seed; for (int i = 0; i < 60000; ++i) s = (s * 17 + i) & 0x7fff; return s; }\n",
    );
    for i in 0..80 {
        writeln!(pad, "static_assert(spin({i}) != 99999999);").unwrap();
    }

    for (mode_name, mode_flag) in [("ladders", "--site-ladders"), ("engine", "--judged-control")] {
        let clean = run_eviction_case(&pad, mode_name, mode_flag, false);
        let evicted = run_eviction_case(&pad, mode_name, mode_flag, true);
        assert_eq!(
            clean, evicted,
            "{mode_name}: evicted patch must be byte-identical to clean patch"
        );
    }
}
