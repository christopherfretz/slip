//! WP-405: a unit whose after-image retargets a using-directive, or refuses
//! one for its visibility, is answered in Kiln's projection with the directive
//! as written (Kiln's split reads a written directive whose nominee it renames
//! as nominating the renamed namespace; a refused directive is not edited).
//! Slip refused the whole unit's projection for these before
//! (`projection_directive_edit`): a Slip pre-refusal of what Kiln certifies.
//! A directive the claims leave as written while Kiln's projection reads it
//! renamed still refuses: the projection's input is what the claims write.
use super::*;

/// The `sites_by_reason` keys of round `n` (1-based).
fn round_sites(summary: &Value, n: usize) -> Vec<String> {
    match get_field(&rounds_of(summary)[n - 1], "sites_by_reason") {
        Some(Value::Object(sites)) => sites.iter().map(|(k, _)| k.clone()).collect(),
        _ => Vec::new(),
    }
}

/// Every member of `legacy` moves, so both directives are retargeted, and
/// the qualified use is certified in the projection.
#[test]
fn wp405_retargeted_directive_of_a_whole_rename_is_certified() {
    let (summary, patch) = migrate_patch(
        "wp405-retarget-whole",
        &[
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\nusing namespace legacy::sys;\n\
                 int user() { return f() + g() + legacy::f(); }\n",
            ),
            (
                "own.h",
                "#pragma once\nnamespace legacy {\ninline int f() { return 1; }\n\
                 namespace sys { inline int g() { return 2; } }\n}\n",
            ),
        ],
        "",
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_u64(&summary, "rounds_run"), Some(1), "{summary:?}");
    assert!(round_sites(&summary, 1).is_empty(), "{summary:?}");
    for line in [
        "+using namespace acme;\n",
        "+using namespace acme::sys;\n",
        "+int user() { return f() + g() + acme::f(); }\n",
    ] {
        assert!(patch.contains(line), "{line}: {patch}");
    }
}

/// The directive reaches only the mover, so it is retargeted, but `legacy`
/// keeps a staying opening below it: in Kiln's projection the written
/// directive nominates the retained part, the relative `acme::f` is not
/// certified, and the rooted form is (a rooted lookup does not use the
/// global namespace's directives once `acme` is found).
#[test]
fn wp405_retargeted_directive_of_a_split_nominee_is_answered_by_kiln() {
    let (summary, patch) = migrate_patch(
        "wp405-retarget-split",
        &[(
            "a.cpp",
            "namespace legacy {\ninline int f() { return 1; }\n}\nusing namespace legacy;\n\
             int user() { return f() + legacy::f(); }\nnamespace legacy {\n\
             inline int k() { return 2; }\n}\nint other() { return legacy::k(); }\n",
        )],
        "stay legacy::k()\n",
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_u64(&summary, "rounds_run"), Some(1), "{summary:?}");
    assert!(round_sites(&summary, 1).is_empty(), "{summary:?}");
    for line in ["+using namespace acme;\n", "+int user() { return f() + ::acme::f(); }\n"] {
        assert!(patch.contains(line), "{line}: {patch}");
    }
}

/// A directive refused for its visibility is not edited: its refusal is the
/// round's only site, and no spelling of the unit is refused with it.
#[test]
fn wp405_directive_refused_for_its_visibility_is_no_projection_input() {
    let (summary, patch) = migrate_patch(
        "wp405-refuse-visibility",
        &[(
            "a.cpp",
            "namespace legacy {\ninline int f() { return 1; }\n}\nusing namespace legacy;\n\
             int user() { return f() + legacy::f(); }\nnamespace legacy {\n\
             namespace sys { inline int k() { return 2; } }\n}\n\
             int other() { return legacy::sys::k(); }\n",
        )],
        "stay legacy::sys::k()\n",
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(round_sites(&summary, 1), ["directive_visibility_unknown"], "{summary:?}");
    assert!(spell_codes(&summary).is_empty(), "{summary:?}");
    assert!(round_sites(&summary, 2).is_empty(), "{summary:?}");
    assert!(patch.is_empty(), "{patch}");
}

/// WP-394's directive beside the destination: `b.cpp`'s only `legacy` opening
/// moves, so Kiln's split renames `legacy` there whole, but `acme` has
/// residents, so the plan keeps `using namespace legacy;` as written. Kiln's
/// projection reads it as nominating the renamed namespace (and certified
/// `g()` through it, an image clang rejects), so the projection's input is not
/// what the claims write: every spelling of the unit refuses
/// `projection_directive_edit`, here `g` (Kiln request: an input for a written
/// directive kept while its nominee is renamed).
#[test]
fn wp405_directive_kept_while_its_nominee_is_renamed_refuses() {
    let a = "namespace acme { inline int e() { return 6; } }\nnamespace legacy {\n\
             inline int f() { return 1; }\n}\nint u() { return legacy::f() + acme::e(); }\n";
    let b = "namespace legacy {\ninline int g() { return 1; }\n}\nusing namespace legacy;\n\
             int w() { return g(); }\n";
    let (root, summary, patch) =
        migrate_units("wp405-kept-renamed", &[("a.cpp", a), ("b.cpp", b)], &["a.cpp", "b.cpp"], "");
    let pins = fs::read_to_string(root.join("store/pins-explain.1")).unwrap();
    let at = b.find("g(); }").unwrap();
    let site = format!("/b.cpp\t{at}\t{}\tlegacy::g()\t", at + 1);
    let refused: Vec<&str> = pins
        .lines()
        .filter(|l| l.starts_with("site\tsite_refused\tspell_rejected\t") && l.contains(&site))
        .collect();
    assert_eq!(refused.len(), 1, "{pins}");
    assert!(refused[0].ends_with("\tspell=projection_directive_edit"), "{pins}");
    // Round 2 pins `g`: `b.cpp` is not edited, and the directive stays valid.
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert!(!patch.contains("b.cpp"), "{patch}");
}
