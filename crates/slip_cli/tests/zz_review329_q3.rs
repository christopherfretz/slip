//! Review-329 Q3 probe (zz): a wrapped TU with a refused (macro-written) opening
//! and a `void` retained declarator. Does round 1 pin the paired directive's movers?
use super::*;

fn q3_run(tag: &str, refused: bool) -> (String, Vec<String>) {
    let root = test_root(tag);
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(
        src.join("lookup.h"),
        "#pragma once\nnamespace legacy {\nint outside() { return 0; }\nnamespace sys {\n\
         int moving() { return 0; }\nvoid run();\nint moving2() { return 0; }\n}\n}\n",
    )
    .unwrap();
    let other = if refused {
        "#pragma once\n#define OPEN_LEGACY namespace legacy {\nOPEN_LEGACY\nint formatv() { return 0; }\n}\n"
    } else {
        "#pragma once\nnamespace legacy {\nint formatv() { return 0; }\n}\n"
    };
    fs::write(src.join("other.h"), other).unwrap();
    fs::write(
        src.join("main.cpp"),
        "#include \"lookup.h\"\n#include \"other.h\"\nusing namespace legacy;\nvoid sys::run() {}\n\
         int main() { sys::run(); return outside() + sys::moving() + sys::moving2() + formatv(); }\n",
    )
    .unwrap();
    let policy = root.join("policy");
    fs::write(&policy, "stay legacy::sys::run\n").unwrap();
    let rounds = root.join("rounds");
    let patch = root.join("final.patch");
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["main.cpp"]);
    let args: Vec<OsString> = vec![
        "migrate".into(),
        "run".into(),
        "--db".into(),
        cdb.into(),
        "--from".into(),
        "legacy".into(),
        "--to".into(),
        "acme".into(),
        "--owned".into(),
        src.clone().into(),
        "--policy".into(),
        policy.into(),
        "--store".into(),
        root.join("store").into(),
        "--max-rounds".into(),
        "6".into(),
        "--patch".into(),
        patch.clone().into(),
        "--rounds-dir".into(),
        rounds.clone().into(),
        "--relative-to".into(),
        src.clone().into(),
        "-j".into(),
        "1".into(),
    ];
    let (code, out, err) = run_slip_env(&args, Some("1"));
    eprintln!("Q3 {tag}: exit={code}\nstdout={out}\nstderr={err}");
    let mut per_round = Vec::new();
    for n in 1..=6 {
        if let Ok(text) = fs::read_to_string(rounds.join(format!("round-{n}.json"))) {
            eprintln!("Q3 {tag} round-{n}: {text}");
            per_round.push(text);
        }
    }
    let p = fs::read_to_string(&patch).unwrap_or_default();
    eprintln!("Q3 {tag} patch:\n{p}");
    (p, per_round)
}

#[test]
fn zz_r329_q3_migrate_run_refused_opening() {
    let (ctl, ctl_rounds) = q3_run("zz-r329-q3-ctl", false);
    let (refd, ref_rounds) = q3_run("zz-r329-q3-ref", true);
    eprintln!("Q3 rounds ctl={} ref={}", ctl_rounds.len(), ref_rounds.len());
    // In the control, outside moves (`acme { int outside`). The refused run must
    // move it too; pinning it is the paired-mover over-pin.
    assert!(ctl.contains("+namespace acme {"), "{ctl}");
    let moved = |p: &str| !p.contains("stay") && p.contains("+namespace acme {\n int outside()");
    eprintln!("Q3 outside moved ctl={} ref={}", moved(&ctl), moved(&refd));
}
