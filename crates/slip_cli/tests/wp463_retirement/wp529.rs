//! A missing sidecar at rollback cannot authorize a later restore.
use super::{
    Access, Digest, Phase, START, Store, Value, env, fs, json, oracle, proc, rows, scratch,
};
use std::path::Path;

#[path = "../migrate_run/wp529_fixture.rs"]
mod fixture;

pub(super) fn check(mode: &str) {
    let root = scratch::Scratch::in_test_root_or_temp(mode).unwrap().canonicalized().unwrap();
    fixture::sources(&root, 1);
    let src = root.join("src");
    let points = mode == "wp529_missing_points";
    if points {
        // Without the alias the call still compiles, but selects the
        // wrong overload. This gives a real finding with source points.
        let path = src.join("gen.inc");
        let call = fs::read_to_string(&path).unwrap();
        fs::write(
            path,
            format!(
                "namespace spare {{ inline int Name0(long){{return 0;}} }}\n\
             namespace legacy {{ using namespace spare; }}\n{call}"
            ),
        )
        .unwrap();
    }
    let cc = oracle::oracle().as_command_word().display();
    let db = ["m.cpp", "third.cpp"].map(|file| {
        let dir = src.display();
        format!(r#"{{"directory":"{dir}","file":"{dir}/{file}","arguments":["{cc}","-std=c++20","-c","{dir}/{file}"]}}"#)
    });
    fs::write(src.join("compile_commands.json"), format!("[{}]", db.join(","))).unwrap();
    let run = |dir: &Path, reuse| {
        let output =
            fixture::command(proc::program(env::current_exe().unwrap()), &root, dir, 6, reuse)
                .env("WP463_PROBE", mode)
                .output()
                .unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        json::parse(&fs::read(dir.join("summary.json")).unwrap()).unwrap()
    };
    let on = root.join("on");
    let off = root.join("off");
    let summary = run(&on, true);
    let ladder = rows(&summary, "rounds")[0].get("site_ladders").unwrap();
    let steps = rows(ladder, "blame");
    let stage = |i: usize| steps[i].get("isolation").unwrap().get("stage").unwrap().as_str();
    let retry = if points {
        assert_eq!(stage(2), Some("control"));
        assert_eq!(stage(3), Some("harm"));
        assert_eq!(stage(4), Some("restored"));
        assert!(steps[4].get("isolation").unwrap().get("reused_from").is_none());
        4
    } else {
        // A lost diagnostic also marks the reader incomplete. Isolation
        // cancels the reservation and the ordinary judge retries at once.
        assert_eq!(stage(2), Some("incomplete"));
        assert_eq!(rows(&steps[2], "no_verdict").len(), 1);
        3
    };
    assert_eq!(summary.get("stop_reason").unwrap().as_str(), Some("refusal_free"));
    assert_eq!(steps.len(), retry + 2);
    assert_eq!(steps[retry].get("overlay"), steps[2].get("overlay"));
    let lost = &rows(&steps[2], "refutations")[0];
    assert_eq!(lost.get("target"), Some(&Value::Null));
    assert_eq!(
        lost.get("reason").unwrap().as_str(),
        Some(if points { "finding" } else { "diagnostic" })
    );
    assert_eq!(rows(&steps[retry], "refutations"), rows(&steps[0], "refutations"));
    assert!(rows(&steps[retry], "refutations")[0].get("target").unwrap().get("lo").is_some());
    assert_eq!(rows(&summary, "judge_passes").len(), steps.len());
    let plan = Digest::from_hex(summary.get("plan").unwrap().as_str().unwrap()).unwrap();
    let store = Store::open(&on.join("store"), Access::Shared).unwrap();
    assert!(
        store.latest_run_of_round(&plan, Phase::Verify, START + retry as u64).unwrap().is_some()
    );

    let fresh = run(&off, false);
    assert_eq!(fresh.get("stop_reason"), summary.get("stop_reason"));
    assert_eq!(fresh.get("overlay"), summary.get("overlay"));
    assert_eq!(rows(&fresh, "rounds")[0].get("site_ladders"), Some(ladder));
    assert_eq!(
        fs::read(on.join("final.patch")).unwrap(),
        fs::read(off.join("final.patch")).unwrap()
    );
}
