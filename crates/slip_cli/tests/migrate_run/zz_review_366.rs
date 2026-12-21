//! Review probe: a clean control that wins on a final reused restore, at a
//! budget equal to the comparisons the reuse run spends.
use super::*;

#[path = "wp529_fixture.rs"]
mod fixture;

fn bank_sources(root: &Path) {
    let src = root.join("src");
    fixture::sources(root, 1);
    let header = fs::read_to_string(src.join("def.h")).unwrap();
    fs::write(
        src.join("def.h"),
        format!(
            "namespace acme {{ inline int leftover() {{return 3;}} }}\n{header}\
         #ifndef THIRD\nnamespace legacy {{ using namespace acme; struct T0 {{}}; }}\n#endif\n"
        ),
    )
    .unwrap();
    let generated = fs::read_to_string(src.join("gen.inc")).unwrap();
    fs::write(
        src.join("gen.inc"),
        format!(
            "#ifdef PIN\nnamespace legacy {{ static_assert(sizeof(T0)>0); }}\n#else\n{generated}#endif\n"
        ),
    )
    .unwrap();
    fs::write(src.join("pin.cpp"), "#define PIN\n#include \"def.h\"\n#include \"gen.inc\"\n")
        .unwrap();
    write_cdb(&src, oracle::oracle().as_command_word(), &["m.cpp", "third.cpp", "pin.cpp"]);
}

fn go(root: &Path, name: &str, budget: usize, reuse: bool) -> (Value, Vec<u8>) {
    let dir = root.join(name);
    let out = fixture::command(proc::program(slip_bin()), root, &dir, budget, reuse)
        .args(["--passes", "1"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let s = json::parse(&fs::read(dir.join("summary.json")).unwrap()).unwrap();
    let patch = fs::read(dir.join("final.patch")).unwrap_or_default();
    let ladder = s.get("rounds").and_then(|r| r.as_array()).and_then(|r| r.first()).and_then(|r| r.get("site_ladders"));
    let stages: Vec<String> = ladder
        .and_then(|l| l.get("blame"))
        .and_then(|b| b.as_array())
        .map(|b| {
            b.iter()
                .map(|p| {
                    let i = p.get("isolation");
                    format!(
                        "{}{}",
                        i.and_then(|i| i.get("stage")).and_then(|v| v.as_str()).unwrap_or("-"),
                        i.and_then(|i| i.get("reused_from")).map(|_| "*").unwrap_or("")
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    eprintln!(
        "ZZ {name}: budget {budget} reuse {reuse} stop {:?} judge_rounds {:?} overlay {:?} patch {} B steps {:?}",
        get_str(&s, "stop_reason"),
        get_u64(&s, "judge_rounds"),
        get_str(&s, "overlay"),
        patch.len(),
        stages
    );
    (s, patch)
}

#[test]
fn zz_review_366_final_reused_restore_at_a_tight_budget() {
    let root = test_root("zz-366-tight");
    bank_sources(&root);
    let (on5, p_on5) = go(&root, "on5", 5, true);
    let (off5, p_off5) = go(&root, "off5", 5, false);
    let (on6, p_on6) = go(&root, "on6", 6, true);
    let (off6, p_off6) = go(&root, "off6", 6, false);
    eprintln!("ZZ on5==off5 patch {} on5==on6 patch {} on6==off6 patch {}", p_on5 == p_off5, p_on5 == p_on6, p_on6 == p_off6);
    // Equal budgets agree (no wrong image either way).
    assert_eq!(p_on5, p_off5);
    assert_eq!(p_on6, p_off6);
    assert_eq!(get_u64(&on6, "judge_rounds"), Some(5));
    let _ = off5;
    // The reuse run spends five comparisons at budget 6. With budget 5 the
    // final restore would cost none, so it should publish the same image.
    // At the head it stops with incomplete_verification and no patch.
    assert_eq!(get_str(&on5, "stop_reason"), Some("refusal_free"), "reused final restore needs a spare judge round");
    assert_eq!(p_on5, p_on6);
}
