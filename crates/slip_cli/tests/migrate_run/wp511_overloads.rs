//! Both readers see the declaration in b.h after the earlier overload in a.h.
//! Only the generated calls need an import. The other reader can be rewritten.
use super::wp463_ladders::{report, rows};
use super::wp511_alias::{declared_keys, run, verified_readers};
use super::*;
use slip_model::Shard;
use slip_model::verdict::VerdictKind;

#[test]
fn wp511_overload_split_across_headers() {
    // An import in a.h alone would bind this call to Name(long).
    check("split", "constexpr", "static_assert(legacy::Name(42) == 2);");
}

#[test]
fn wp511_two_overloads_one_name_insertions() {
    check("two", "inline", "int x1 = legacy::Name(1L);\nint x2 = legacy::Name(42);");
}

fn check(tag: &str, specifier: &str, generated: &str) {
    let root = test_root(&format!("wp511-overload-{tag}"));
    let a = format!("namespace legacy {{ {specifier} int Name(long){{return 1;}} }}\n");
    let b = format!("namespace legacy {{ {specifier} int Name(int){{return 2;}} }}\n");
    let files = [
        ("a.h", a.as_str()),
        ("b.h", b.as_str()),
        ("reader.cpp", "#include \"def.h\"\nint other_reader(){ return legacy::Name(1L); }\n"),
    ];
    let execute = if tag == "two" { wp511_alias::trial } else { run };
    let result =
        execute(&root, "#include \"a.h\"\n#include \"b.h\"\n", generated, "", &files, false);
    let ladder = report(&result);
    let repairs = rows(ladder, "repairs");
    let first = &repairs[0];
    assert_eq!(get_str(first, "kind"), Some("old_spelling_alias"));
    assert_eq!(get_str(first, "text"), Some(" namespace legacy { using ::acme::Name; } "));
    if tag == "two" {
        // Each overload selects its own opening. The WP-512 comparison
        // refuses the repeated declaration key. WP-516 must supply one
        // import with both shadows before this case can publish.
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        assert_eq!(repairs.len(), 2);
        assert!(rows(ladder, "aliases").is_empty());
        assert_eq!(get_u64(&result, "alias_count"), Some(0));
        assert!(rows(ladder, "pins").is_empty());
        let mut keys = std::collections::BTreeSet::new();
        for ((lo, _), (path, header)) in
            generated.match_indices("legacy::Name").zip([("/a.h", a), ("/b.h", b)])
        {
            let repair = repairs.iter().find(|r| get_u64(r, "lo") == Some(lo as u64)).unwrap();
            assert_eq!(get_str(repair, "kind"), Some("old_spelling_alias"));
            let slot = repair.get("insertion").unwrap();
            assert!(get_str(slot, "path").unwrap().ends_with(path));
            assert_eq!(get_u64(slot, "lo"), Some(header.trim_end().len() as u64));
            assert_eq!(get_str(slot, "slot"), Some("After/2"));
            keys.extend(strs(repair, "created"));
        }
        assert_eq!(keys.len(), 3);
        assert!(patch.is_empty());
        assert_eq!(get_str(&result, "stop_reason"), Some("incomplete_verification"));
        assert_eq!(result.get("overlay"), Some(&Value::Null));
        rejected_duplicate(&root, &result, &keys);
        return;
    }
    let slot = first.get("insertion").unwrap();
    assert!(get_str(slot, "path").unwrap().ends_with("/b.h"));
    assert_eq!(get_u64(slot, "lo"), Some(b.trim_end().len() as u64));
    assert_eq!(get_str(slot, "slot"), Some("After/2"));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    // WP-516 accounts for the other overload's shadow. Until then the
    // judge must refuse this insertion and fall through to a hard pin.
    let keys = rows(first, "created");
    assert_eq!(keys.len(), 2);
    let rejected = &rows(ladder, "blame")[1];
    let errors = rows(rejected, "refutations");
    assert_eq!(errors.len(), 2);
    for error in errors {
        assert_eq!(get_str(error, "reason"), Some("finding"));
        assert_eq!(get_str(error, "blame"), Some("edited"));
        assert_eq!(error.get("target"), Some(slot));
        let evidence = error.get("evidence").unwrap();
        assert_eq!(get_str(evidence, "kind"), Some("Added"));
        assert_eq!(get_str(evidence.get("post").unwrap(), "node"), Some("using_shadow"));
        assert!(!keys.contains(evidence.get("key").unwrap()));
    }
    for (lo, _) in generated.match_indices("legacy::Name") {
        for kind in ["old_spelling_alias", "hard_pin"] {
            assert!(repairs.iter().any(|r| {
                get_str(r, "kind") == Some(kind) && get_u64(r, "lo") == Some(lo as u64)
            }));
        }
    }
    assert_eq!(get_u64(&result, "alias_count"), Some(0));
    assert!(rows(ladder, "aliases").is_empty());
    assert!(!rows(ladder, "pins").is_empty());
    assert!(declared_keys(&root).is_empty());
    assert!(!patch.contains("using ::acme::Name;"));
    verified_readers(&root, &result);
}

// The two physical openings account for five direct uses but only
// three distinct keys. Check the records before the aggregate fold.
fn rejected_duplicate(root: &Path, result: &Value, keys: &std::collections::BTreeSet<String>) {
    let [_, trial] = rows(report(result), "blame") else { panic!() };
    let round = get_u64(trial, "verify_round").unwrap();
    let plan = Digest::from_hex(get_str(result, "plan").unwrap()).unwrap();
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    assert_eq!(rows(trial, "no_verdict").len(), 2);
    assert_eq!(rows(result, "units").len(), 2);
    for unit in rows(result, "units") {
        let observer = Digest::from_hex(get_str(unit, "observer").unwrap()).unwrap();
        assert!(rows(trial, "no_verdict").contains(unit.get("observer").unwrap()));
        let raw = store.read_shard(&plan, Phase::Verify, round, &observer).unwrap().unwrap();
        let shard = Shard::from_bytes(&raw).unwrap();
        let verdict = shard.verdict.unwrap();
        assert_eq!(verdict.kind, VerdictKind::Verified);
        assert_eq!(
            verdict.used.iter().map(ToString::to_string).collect::<std::collections::BTreeSet<_>>(),
            *keys
        );
        let usage = shard.rule_use.unwrap();
        let [rule] = usage.uses.as_slice() else { panic!() };
        assert_eq!(rule.direct, 5);
        let imports = usage.created;
        let generated = get_str(unit, "main_path").unwrap().ends_with("/m.cpp");
        assert_eq!(imports.len(), 2 + usize::from(generated));
        assert!(imports.iter().all(|i| i.declaration == imports[0].declaration));
        assert_eq!(
            imports.iter().map(|i| i.shadow).collect::<std::collections::BTreeSet<_>>().len(),
            2
        );
        assert_eq!(imports.iter().filter(|i| i.resolved).count(), if generated { 2 } else { 0 });
    }
}
