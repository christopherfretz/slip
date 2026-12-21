//! WP-515. A file-scope nomination with a rebuilt reader and a split
//! namespace. A broad second directive would make Intrinsic ambiguous.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;
use slip_model::Shard;

fn trial(root: &Path, decl: &str, body: &str, others: &[(&str, &str)]) -> Value {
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
        &["--site-ladders", "--rebuilt", rebuilt.to_str().unwrap()],
    )
}

fn shards(root: &Path, result: &Value, round: u64) -> Vec<Shard> {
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
