//! A refusal at the final combined comparison must clear widening
//! from both reports, even when a banked pass lists the import.
use super::{Job, START, Shard, Value, env, fs, json, oracle, proc, rows, scratch};
use std::io::Write as _;

pub(super) const MODE: &str = "wp516_clear";

pub(super) fn alter(job: &Job, shard: &mut Shard) {
    // Pass 1 compares to START. Pass 2 compares to its banked input.
    // Only the final gate and its replays then return to START.
    let marker = job.store_path().join("withheld-rounds");
    if job.post.as_ref().unwrap().pre != START {
        fs::write(marker, []).unwrap();
    } else if marker.exists() {
        // Leave the actual mismatch in place and withhold its waiver.
        let waiver = shard.by_outcome.take().unwrap();
        assert!(!waiver.nominations.is_empty());
        let mut record = fs::OpenOptions::new().append(true).open(marker).unwrap();
        writeln!(record, "{}", job.round).unwrap();
    }
}

pub(super) fn check() {
    let root = scratch::Scratch::in_test_root_or_temp(MODE).unwrap().canonicalized().unwrap();
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    fs::write(
        src.join("def.h"),
        "namespace acme {constexpr int choose(int){return 2;}}\n\
         namespace legacy {constexpr int choose(long){return 1;}}\n\
         namespace legacy { namespace Intrinsic { inline int old(){return 1;} } }\n\
         namespace legacy { namespace Intrinsic { inline int moved(){return 3;} } }\n\
         namespace legacy { inline int other(){return 4;} }\n",
    )
    .unwrap();
    fs::write(src.join("gen.inc"), "int z=Intrinsic::old();\nint a=choose(1L);\n").unwrap();
    fs::write(
        src.join("m.cpp"),
        "#include \"def.h\"\nusing namespace legacy;\n#include \"gen.inc\"\n",
    )
    .unwrap();
    // The independent WP-476 replay control supplies the second bank.
    fs::write(src.join("b.cpp"), "namespace acme { using S=int; }\nnamespace legacy { struct S; int spare(){return 0;} }\nint main(){return legacy::spare();}\n").unwrap();
    fs::write(root.join("policy"), "stay legacy::Intrinsic::old\n").unwrap();
    let cc = oracle::oracle().as_command_word().display();
    let dir = src.display();
    let db = ["m.cpp", "b.cpp"].map(|file| {
        format!(r#"{{"directory":"{dir}","file":"{dir}/{file}","arguments":["{cc}","-std=c++20","-c","{dir}/{file}"]}}"#)
    });
    fs::write(src.join("compile_commands.json"), format!("[{}]", db.join(","))).unwrap();
    let output = proc::program(env::current_exe().unwrap())
        .env("SLIP_HARNESS", "1")
        .env("WP463_PROBE", MODE)
        .args(["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"])
        .args(["--site-ladders", "--passes", "2", "--judge-rounds", "5"])
        .arg("--db")
        .arg(src.join("compile_commands.json"))
        .arg("--owned")
        .arg(&src)
        .arg("--readonly")
        .arg(src.join("dep"))
        .arg("--rebuilt")
        .arg(src.join("gen.inc"))
        .arg("--policy")
        .arg(root.join("policy"))
        .arg("--store")
        .arg(root.join("store"))
        .arg("--summary")
        .arg(root.join("summary"))
        .arg("--relative-to")
        .arg(&src)
        .arg("--patch")
        .arg(root.join("patch"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let result = json::parse(&fs::read(root.join("summary")).unwrap()).unwrap();
    let [one, two] = rows(&result, "passes") else { panic!() };
    for pass in [one, two] {
        assert_eq!(pass.get("state").unwrap().as_str(), Some("banked"));
    }
    let first = rows(&result, "rounds")[0].get("site_ladders").unwrap();
    let [alias] = rows(first, "aliases") else { panic!() };
    assert_eq!(
        rows(alias, "shadows")
            .iter()
            .filter(|s| s.get("widening") == Some(&Value::Bool(true)))
            .count(),
        1
    );
    let last = two.get("judge_round").unwrap().as_u64().unwrap();
    let withheld = fs::read_to_string(root.join("store/withheld-rounds")).unwrap();
    let rounds: Vec<_> = withheld.lines().map(|s| s.parse::<u64>().unwrap()).collect();
    let replays = rows(&result, "replays").len() as u64;
    assert!(replays > 0);
    assert_eq!(rounds, (last + 1..=last + 1 + replays).collect::<Vec<_>>());
    assert_eq!(result.get("stop_reason").unwrap().as_str(), Some("verify_rejected"));
    assert_eq!(result.get("overlay"), Some(&Value::Null));
    assert!(fs::read(root.join("patch")).unwrap().is_empty());
    assert_eq!(result.get("alias_count").unwrap().as_u64(), Some(0));
    assert_eq!(result.get("widening_count").unwrap().as_u64(), Some(0));
    assert!(rows(&result, "widening").is_empty());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("widening_count=0"));
    assert!(!stdout.contains("widening declaration="));
}
