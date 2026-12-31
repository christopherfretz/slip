//! Both readers see the declaration in b.h after the earlier overload in a.h.
//! Only the calls in a macro whose parameter is called `acme` need an import. The
//! other reader can be rewritten.
use super::wp463_ladders::{report, rows};
use super::wp511_alias::{declared_keys, run, verified_readers};
use super::*;

#[test]
fn wp511_overload_split_across_headers() {
    // An import in a.h alone would bind this call to Name(long).
    check(
        "split",
        "constexpr",
        "#define KEEP(acme) legacy::Name(42)\nstatic_assert(KEEP(0) == 2);",
    );
}

#[test]
fn wp511_two_overloads_one_name_insertions() {
    check(
        "two",
        "inline",
        "#define KEEP1(acme) legacy::Name(1L)\n#define KEEP2(acme) legacy::Name(42)\n\
         int x1 = KEEP1(0);\nint x2 = KEEP2(0);",
    );
}

fn check(tag: &str, specifier: &str, calls: &str) {
    let root = test_root(&format!("wp511-overload-{tag}"));
    let a = format!("namespace legacy {{ {specifier} int Name(long){{return 1;}} }}\n");
    let b = format!("namespace legacy {{ {specifier} int Name(int){{return 2;}} }}\n");
    let files = [
        ("a.h", a.as_str()),
        ("b.h", b.as_str()),
        ("reader.cpp", "#include \"def.h\"\nint other_reader(){ return legacy::Name(1L); }\n"),
    ];
    let result = run(&root, "#include \"a.h\"\n#include \"b.h\"\n", calls, "", &files, false);
    let ladder = report(&result);
    let repairs = rows(ladder, "repairs");
    let first = &repairs[0];
    assert_eq!(get_str(first, "kind"), Some("old_spelling_alias"));
    assert_eq!(get_str(first, "text"), Some(" namespace legacy { using ::acme::Name; } "));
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
    for (lo, _) in calls.match_indices("legacy::Name") {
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
