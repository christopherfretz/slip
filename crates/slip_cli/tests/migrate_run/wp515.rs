//! WP-515. A file-scope nomination with a rebuilt reader and a split
//! namespace. A broad second directive would make Intrinsic ambiguous.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;
use slip_model::Shard;

pub(super) fn trial(root: &Path, decl: &str, body: &str, others: &[(&str, &str)]) -> Value {
    let header = format!(
        "{decl}\nnamespace legacy {{ namespace Intrinsic {{ inline int old(){{return 1;}} }} }}\nnamespace legacy {{ namespace Intrinsic {{ inline int moved(){{return 3;}} }} }}\nnamespace legacy {{ inline int other(){{return 4;}} }}\n"
    );
    let generated = format!("int z=Intrinsic::old();\n{body}\n");
    let mut files = vec![("def.h", header.as_str()), ("gen.inc", generated.as_str())];
    files.extend_from_slice(others);
    let rebuilt = root.join("src/gen.inc");
    run_with_options(
        root,
        "5",
        "#include \"def.h\"\nusing namespace legacy;\n#include \"gen.inc\"\n",
        "stay legacy::Intrinsic::old\n",
        &files,
        &[
            "--site-ladders",
            "--rebuilt",
            rebuilt.to_str().unwrap(),
            "--declared",
            root.join("declared").to_str().unwrap(),
        ],
    )
}

pub(super) fn shards(root: &Path, result: &Value, round: u64) -> Vec<Shard> {
    let id = |v: &Value, k: &str| Digest::from_hex(get_str(v, k).unwrap()).unwrap();
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    rows(result, "units")
        .iter()
        .map(|reader| {
            let raw = store
                .read_shard(&id(result, "plan"), Phase::Verify, round, &id(reader, "observer"))
                .unwrap()
                .unwrap();
            Shard::from_bytes(&raw).unwrap()
        })
        .collect()
}

#[test]
fn wp515_split_directive_publishes_one_alias_and_its_witnessed_pair() {
    let root = test_root("wp515-split");
    let result = trial(
        &root,
        "namespace legacy { struct AttributeSet { static int get(){return 1;} }; }",
        "AttributeSet v; int x=AttributeSet::get();",
        &[],
    );
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
    let ladder = report(&result);
    let [alias] = rows(ladder, "aliases") else { panic!("{ladder:?}") };
    assert_eq!(rows(alias, "sites").len(), 2);
    assert_eq!(get_u64(&result, "created_rechecks"), Some(0));
    assert_eq!(get_u64(&result, "widening_count"), Some(0));
    assert_eq!(rows(alias, "shadows").len(), 1);
    assert!(rows(ladder, "pins").is_empty());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert_eq!(patch.matches("namespace legacy { using ::acme::AttributeSet; }").count(), 1);
    wp343_compile_image("wp515", &root.join("src"), &root.join("vfs.json"), &["m.cpp"], &patch);
    let gate = rows(&result, "rounds")[0].get("publication").unwrap();
    let readers = shards(&root, &result, get_u64(gate, "verify_round").unwrap());
    let tier = readers[0].by_outcome.as_ref().unwrap();
    assert_eq!(tier.waived[0].cause, "nomination/witnessed_same");
    assert_eq!(tier.nominations[0].sites[0].witnesses, 3);
    assert!(tier.nominations[0].sites[0].widened.is_empty());
}

const OVERLOADS: &str = "namespace acme {constexpr int choose(int){return 2;}}\nnamespace legacy {constexpr int choose(long){return 1;}}";

fn overload(root: &Path, second: bool) -> Value {
    let mut extra = vec![];
    if second {
        extra.push((
            "b.cpp",
            "#include \"def.h\"\nusing namespace legacy;\n#define SECOND\n#include \"gen.inc\"\n",
        ));
    }
    trial(
        root,
        OVERLOADS,
        "#ifdef SECOND\nint b=choose(1);\n#else\nint a=choose(1L);\n#endif",
        &extra,
    )
}

// The directive pair is tried before the alias. Its ambiguity and
// rollback are distinct judgments. Read the first image with the alias,
// even if completing its advertised shadows repeated verification.
pub(super) fn judged_alias<'a>(l: &'a Value, alias: &Value) -> &'a Value {
    let [_, pair, restored, trial, ..] = rows(l, "blame") else { panic!() };
    assert_eq!(restored.get("verify_round"), alias.get("verify_round"));
    assert_ne!(pair.get("overlay"), restored.get("overlay"));
    assert_ne!(trial.get("overlay"), restored.get("overlay"));
    trial
}

fn refused_trial(root: &Path, result: &Value) -> Vec<Shard> {
    let l = report(result);
    let [alias, ..] = rows(l, "repairs") else { panic!("{l:?}") };
    assert_eq!(get_str(alias, "text"), Some(" namespace legacy { using ::acme::choose; } "));
    assert!(rows(l, "aliases").is_empty());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(!patch.contains("using ::acme::choose;"));
    let trial = judged_alias(l, alias);
    shards(root, result, get_u64(trial, "verify_round").unwrap())
}

#[test]
fn wp516_a_alone_gets_the_two_consumed_shadows_on_one_repeat() {
    let root = test_root("wp516-a");
    let result = overload(&root, false);
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"), "{:?}", report(&result));
    assert_eq!(get_u64(&result, "alias_count"), Some(1));
    assert_eq!(get_u64(&result, "created_rechecks"), Some(1));
    assert_eq!(get_u64(&result, "widening_count"), Some(1));
    let [alias] = rows(report(&result), "aliases") else { panic!("{result:?}") };
    let [wide] = rows(&result, "widening") else { panic!("{result:?}") };
    let shadows = rows(alias, "shadows");
    assert_eq!(shadows.len(), 2);
    let extra = shadows.iter().find(|s| s.get("widening") == Some(&Value::Bool(true))).unwrap();
    assert_eq!(extra.get("target"), wide.get("target"));
    assert_eq!(extra.get("key"), wide.get("shadow"));
    let chosen = shadows.iter().find(|s| s.get("widening") == Some(&Value::Bool(false))).unwrap();
    assert_eq!(chosen.get("target"), alias.get("entity"));
    assert_ne!(chosen.get("target"), extra.get("target"));
    let keys = rows(alias, "created");
    assert_eq!(keys.len(), 3);
    assert_eq!(keys.first(), wide.get("declaration"));
    for i in ["created", "shadows"] {
        assert_eq!(rows(report(&result), "repairs")[0].get(i), alias.get(i));
    }
    let mut ids: Vec<_> =
        keys.iter().map(|k| Digest::from_hex(k.as_str().unwrap()).unwrap()).collect();
    let declaration = ids[0];
    ids.sort_unstable();
    let actual = fs::read(root.join("declared")).unwrap();
    assert_eq!(Declared::from_bytes(&actual).unwrap().created(), ids);
    let gate = rows(&result, "rounds")[0].get("publication").unwrap();
    let round = get_u64(gate, "verify_round").unwrap();
    let readers = shards(&root, &result, round);
    let prior = shards(&root, &result, round - 1);
    let before = prior[0].binding.as_ref().unwrap();
    let after = readers[0].binding.as_ref().unwrap();
    assert_eq!(before.overlay, after.overlay);
    assert_eq!(before.pre, after.pre);
    assert_ne!(before.declared, after.declared);
    assert_eq!(after.declared, slip_model::formats::content_id(&actual).unwrap());
    let verdict = readers[0].verdict.as_ref().unwrap();
    assert_eq!(verdict.used, ids);
    assert_eq!(verdict.total, 2);
    let tier = readers[0].by_outcome.as_ref().unwrap();
    assert_eq!(tier.nominations[0].sites[0].widened, vec![declaration]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    wp343_compile_image("wp516", &root.join("src"), &root.join("vfs.json"), &["m.cpp"], &patch);
}

#[test]
fn wp515_wrong_overload_in_b_withdraws_the_alias_for_both_readers() {
    let root = test_root("wp515-a-b");
    let result = overload(&root, true);
    let readers = refused_trial(&root, &result);
    assert_eq!(readers.len(), 2);
    let wrong = readers
        .iter()
        .filter(|s| {
            s.verdict
                .as_ref()
                .unwrap()
                .findings
                .iter()
                .any(|f| f.name.contains("supplied entity differs"))
        })
        .count();
    assert_eq!(wrong, 1);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    if !patch.is_empty() {
        wp343_compile_image(
            "wp515-ab",
            &root.join("src"),
            &root.join("vfs.json"),
            &["m.cpp", "b.cpp"],
            &patch,
        );
    }
}
