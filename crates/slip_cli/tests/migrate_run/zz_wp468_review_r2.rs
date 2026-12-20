//! Review probes for WP-468 (round 2). Not for landing as-is.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

fn fixture(tag: &str, src: &str, extra: &[(&str, &str)]) -> (Value, String) {
    let root = test_root(tag);
    let summary = run_with_options(&root, "5", src, "", extra, &["--site-ladders"]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    let mut files = vec!["m.cpp"];
    files.extend(extra.iter().filter_map(|(f, _)| {
        Path::new(f).extension().is_some_and(|ext| ext.eq_ignore_ascii_case("cpp")).then_some(*f)
    }));
    assert!(
        matches!(get_str(&summary, "stop_reason"), Some("refusal_free" | "base_verified")),
        "{tag} {patch} {:?}",
        report(&summary)
    );
    wp343_compile_image(tag, &root.join("src"), &root.join("vfs.json"), &files, &patch);
    (summary, patch)
}

fn dump(tag: &str, s: &Value, patch: &str) {
    let r = report(s);
    eprintln!("== {tag}\npatch:\n{patch}");
    for k in ["macro_definitions", "pins", "blame", "repairs"] {
        if let Some(v) = get_field(r, k) {
            eprintln!("{k}: {v:?}");
        }
    }
    for site in rows(r, "sites") {
        if !rows(site, "refutations").is_empty() {
            eprintln!("refuted site: {site:?}");
        }
    }
}

/// The refutation lands on the primary's file-written root opening, a
/// member of the definition's unit, not on the definition token.
#[test]
fn zz_wp468_primary_collision_steps_the_definition_back() {
    let (s, patch) = fixture(
        "zz-wp468-primary-collision",
        "#include \"p.h\"\n#include \"defs.h\"\nnamespace acme { namespace yaml { template<class T> struct Traits { int clash; }; } }\nSPEC(int)\n",
        &[
            (
                "p.h",
                "namespace legacy { namespace yaml { template<class T> struct Traits {}; } }\n",
            ),
            (
                "defs.h",
                "#define SPEC(T) namespace legacy { namespace yaml { template<> struct Traits<T> {}; } }\n",
            ),
        ],
    );
    dump("primary-collision", &s, &patch);
    let result = report(&s);
    let def = &rows(result, "macro_definitions")[0];
    assert_eq!(get_str(def, "reason"), Some("proposed"), "{result:?}");
    assert!(patch.is_empty(), "{patch}");
    // The primary's collision is blamed on the unit: the definition steps
    // back with its refutation recorded, and both subjects are pinned.
    let at = rows(result, "sites").iter().find(|r| get_u64(r, "lo") == get_u64(def, "lo")).unwrap();
    assert_eq!(get_u64(at, "rung"), Some(0));
    assert_eq!(get_u64(&rows(at, "refutations")[0], "rung"), Some(1), "{result:?}");
    let pins = rows(result, "pins");
    assert_eq!(pins.len(), 2, "{pins:?}");
    assert!(pins.iter().all(|pin| get_field(pin, "unit") == Some(&Value::Bool(true))), "{pins:?}");
}
