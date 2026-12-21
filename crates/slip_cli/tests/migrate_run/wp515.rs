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

fn refused_trial(root: &Path, result: &Value) -> Vec<Shard> {
    let l = report(result);
    let [alias, ..] = rows(l, "repairs") else { panic!("{l:?}") };
    assert_eq!(get_str(alias, "text"), Some(" namespace legacy { using ::acme::choose; } "));
    assert!(rows(l, "aliases").is_empty());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(!patch.contains("using ::acme::choose;"));
    let trial = &rows(l, "blame")[1];
    shards(root, result, get_u64(trial, "verify_round").unwrap())
}

#[test]
fn wp515_a_alone_with_partial_advertisement_is_withdrawn() {
    // WP-516 changes production to advertise the using and both actual
    // shadows. This control then flips to the fully declared verify case.
    let root = test_root("wp515-a");
    let result = overload(&root, false);
    let readers = refused_trial(&root, &result);
    let findings = &readers[0].verdict.as_ref().unwrap().findings;
    assert!(findings.iter().any(|f| f.name.contains("<shadow acme::choose(int)>")));
    assert!(findings.iter().any(|f| f.name.contains("<using ::acme::choose>")));
    assert!(readers[0].by_outcome.is_none());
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
