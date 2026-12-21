//! Both readers see the declaration in b.h after the earlier overload in a.h.
//! Only the generated calls need an import. The other reader can be rewritten.
use super::wp463_ladders::{report, rows};
use super::wp511_alias::{declared_keys, run, verified_readers};
use super::*;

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
    let result = run(&root, "#include \"a.h\"\n#include \"b.h\"\n", generated, "", &files, false);
    let ladder = report(&result);
    assert_eq!(get_u64(&result, "alias_count"), Some(1));
    assert!(rows(ladder, "pins").is_empty());
    let [alias] = rows(ladder, "aliases") else { panic!("{ladder:?}") };
    assert_eq!(get_str(alias, "text"), Some(" namespace legacy { using ::acme::Name; } "));
    let slot = alias.get("insertion").unwrap();
    assert!(get_str(slot, "path").unwrap().ends_with("/b.h"));
    assert_eq!(get_u64(slot, "lo"), Some(b.trim_end().len() as u64));
    assert_eq!(get_str(slot, "slot"), Some("After/2"));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(rows(ladder, "repairs").iter().any(|r| {
        get_str(r, "kind") == Some("old_spelling_alias")
            && r.get("insertion") == Some(slot)
            && r.get("created") == alias.get("created")
    }));
    let sites = rows(alias, "sites");
    assert_eq!(sites.len(), generated.matches("legacy::Name").count());
    for (lo, _) in generated.match_indices("legacy::Name") {
        assert!(sites.iter().any(|site| {
            get_str(site, "path").unwrap().ends_with("/gen.inc")
                && get_u64(site, "lo") == Some(lo as u64)
        }));
    }
    wp516::check_trial(&format!("{a}{b}"), alias, 2);
    let keys = rows(alias, "created").iter().map(|v| v.as_str().unwrap().to_owned()).collect();
    assert_eq!(declared_keys(&root), keys);
    verified_readers(&root, &result);
    assert_eq!(patch.matches("using ::acme::Name;").count(), 1, "{patch}");
    wp343_compile_image(
        tag,
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp", "reader.cpp"],
        &patch,
    );
}
