//! Change only a verify worker's import groups, before delivery to the
//! real coordinator. The plan, declaration sides and verdict stay intact.
use super::{Job, Shard, Value, env, fs, json, oracle, proc, rows, scratch};
use slip_model::wire::{Decoder, Encoder};
use slip_model::{Digest, formats::content_id};
use std::path::Path;

pub(super) const MODES: [&str; 5] = [
    "wp516_repeat_stable",
    "wp516_repeat_grows",
    "wp516_repeat_shrinks",
    "wp516_missing_group",
    "wp516_wrong_target",
];

pub(super) fn alter(mode: &str, dir: &Path, job: &Job, shard: &Shard) {
    if shard.verdict.is_none() {
        return;
    }
    let id = content_id(&shard.to_bytes()).unwrap();
    let path = dir.join(format!("{id}.placement"));
    let bytes = fs::read(&path).unwrap();
    let mut d = Decoder::new(&bytes);
    assert_eq!(d.digest().unwrap(), job.plan);
    assert_eq!(d.digest().unwrap(), id);
    let mut e = Encoder::new();
    for _ in 0..d.count().unwrap() {
        d.digest().unwrap();
        d.bool().unwrap();
    }
    e.raw(&bytes[..d.offset()]);
    let groups = d.count().unwrap();
    if groups == 0 {
        return;
    }
    assert_eq!(groups, 1);
    let file = d.bytes().unwrap();
    let offset = d.uv().unwrap();
    let declaration = d.digest().unwrap();
    let mut shadows: Vec<_> =
        (0..d.count().unwrap()).map(|_| (d.digest().unwrap(), d.digest().unwrap())).collect();
    // Preserve WP-530 creation links byte for byte.
    let links = &bytes[d.offset()..];
    let image = shard.binding.as_ref().unwrap().overlay.unwrap();
    let seen = job.store_path().join(format!("read-{image}"));
    let repeat = seen.exists();
    if repeat {
        assert_eq!(fs::read(&seen).unwrap(), b"1", "third comparison of {image}");
    }
    fs::write(seen, if repeat { "2" } else { "1" }).unwrap();
    if mode.starts_with("wp516_repeat") {
        assert_eq!(shadows.len(), 2);
        if !repeat || mode == "wp516_repeat_stable" {
            return;
        }
        if mode == "wp516_repeat_grows" {
            shadows.push((Digest([47; 32]), Digest([48; 32])));
        } else {
            shadows.pop();
        }
    } else {
        assert_eq!(shadows.len(), 1);
        if mode == "wp516_missing_group" {
            e.count(0).raw(links);
            fs::write(path, e.into_bytes()).unwrap();
            return;
        }
        shadows[0].1 = Digest([49; 32]);
    }
    e.count(1).bytes(file).uv(offset).digest(&declaration).count(shadows.len());
    for (key, target) in shadows {
        e.digest(&key).digest(&target);
    }
    e.raw(links);
    fs::write(path, e.into_bytes()).unwrap();
}

pub(super) fn check(mode: &str) {
    let root = scratch::Scratch::in_test_root_or_temp(mode).unwrap().canonicalized().unwrap();
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    let resident = if mode.starts_with("wp516_repeat") {
        "namespace acme { constexpr int choose(int){return 2;} }"
    } else {
        ""
    };
    fs::write(src.join("def.h"), format!(
        "{resident}\nnamespace legacy {{ constexpr int choose(long){{return 1;}} }}\nnamespace legacy {{ int spare; }}\n"
    )).unwrap();
    fs::write(src.join("gen.inc"), "int a=legacy::choose(1L);\n").unwrap();
    fs::write(src.join("m.cpp"), "#include \"def.h\"\n#include \"gen.inc\"\n").unwrap();
    let cc = oracle::oracle().as_command_word().display();
    let dir = src.display();
    let db = format!(
        r#"[{{"directory":"{dir}","file":"{dir}/m.cpp","arguments":["{cc}","-std=c++20","-c","{dir}/m.cpp"]}}]"#
    );
    fs::write(src.join("compile_commands.json"), db).unwrap();
    let output = proc::program(env::current_exe().unwrap())
        .env("SLIP_HARNESS", "1")
        .env("WP463_PROBE", mode)
        .args(["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"])
        .args(["--site-ladders", "--judge-rounds", "8"])
        .arg("--db")
        .arg(src.join("compile_commands.json"))
        .arg("--owned")
        .arg(&src)
        .arg("--readonly")
        .arg(src.join("dep"))
        .arg("--rebuilt")
        .arg(src.join("gen.inc"))
        .arg("--store")
        .arg(root.join("store"))
        .arg("--summary")
        .arg(root.join("summary"))
        .arg("--relative-to")
        .arg(&src)
        .arg("--vfs")
        .arg(root.join("vfs"))
        .arg("--patch")
        .arg(root.join("patch"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let result = json::parse(&fs::read(root.join("summary")).unwrap()).unwrap();
    let patch = fs::read_to_string(root.join("patch")).unwrap();
    let reads: Vec<_> = fs::read_dir(root.join("store"))
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().as_encoded_bytes().starts_with(b"read-"))
        .map(|e| fs::read_to_string(e.path()).unwrap())
        .collect();
    let stop = result.get("stop_reason").unwrap().as_str().unwrap();
    let count = |k| result.get(k).unwrap().as_u64().unwrap();
    if mode.starts_with("wp516_repeat") {
        assert_eq!(reads, ["2"], "{mode} {stop}");
        assert_eq!(count("created_rechecks"), 1);
        if mode == "wp516_repeat_stable" {
            assert_eq!(stop, "refusal_free");
            assert_eq!(count("alias_count"), 1);
            assert_eq!(count("widening_count"), 1);
            assert!(patch.contains("using ::acme::choose;"));
            return;
        }
        assert_eq!(stop, "created_set_not_stable");
        assert_eq!(result.get("overlay"), Some(&Value::Null));
        assert!(patch.is_empty());
    } else {
        assert_eq!(reads, ["1"], "{mode} {stop}");
        assert_eq!(count("created_rechecks"), 0);
        assert_eq!(stop, "refusal_free");
        let ladder = rows(&result, "rounds")[0].get("site_ladders").unwrap();
        assert_eq!(count("alias_count"), 0);
        let [pin] = rows(ladder, "pins") else { panic!("{ladder:?}") };
        assert_eq!(pin.get("repair").unwrap().as_str(), Some("hard_pin"));
        let vote = &rows(ladder, "blame")[1];
        let [failure] = rows(vote, "refutations") else { panic!("{vote:?}") };
        assert_eq!(failure.get("reason").unwrap().as_str(), Some("created_import_missing"));
        let alias = &rows(ladder, "repairs")[0];
        assert_eq!(failure.get("target"), alias.get("insertion"));
        assert!(patch.contains("+namespace acme { int spare; }"));
        assert!(!patch.contains("using ::acme::choose;"));
    }
    assert_eq!(count("alias_count"), 0);
    assert_eq!(count("widening_count"), 0);
}
