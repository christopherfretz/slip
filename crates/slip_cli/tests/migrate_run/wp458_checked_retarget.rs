//! WP-458. Projection must certify the exact directive, its spelling, and a
//! whole rename. Clang checks both images and strict Verify checks each edit.
use super::wp361_dir_residue::round_sites;
use super::*;

const NESTED: &str = "namespace legacy { namespace sys { int moved(){return 7;} } }\n";
const DIRECTIVE: &str = "using namespace legacy;\n";
const USER: &str = "int main(){return sys::moved()-7;}\n";
// Keep the negative cases observable by strict Verify after the refusal pins
// the reached mover. A separate opening still moves in the same observer.
const OTHER: &str = "namespace legacy { int independent() { return 3; } }\n";

fn checked(tag: &str, files: &[(&str, &str)], tus: &[&str]) -> (String, Value) {
    let dir = test_root(tag);
    fs::create_dir(dir.join("dep")).unwrap();
    for (path, text) in files {
        fs::write(dir.join(path), text).unwrap();
    }
    for tu in tus {
        let pre = oracle::oracle()
            .compile()
            .args(["-std=c++20", "-fsyntax-only"])
            .arg(dir.join(tu))
            .output()
            .unwrap();
        assert!(pre.status.success(), "{tag}: {}", String::from_utf8_lossy(&pre.stderr));
    }
    let (patch, report, summary) = wp343_run_summary(tag, files, tus);
    wp343_verified(tag, &report, &patch);
    assert_eq!(
        get_u64(get_field(&report, "observers").unwrap(), "verified"),
        Some(tus.len() as u64)
    );
    (patch, summary)
}

fn refused(tag: &str, source: &str, late: &str) {
    let (patch, summary) = checked(tag, &[("a.cpp", source), ("dep/late.h", late)], &["a.cpp"]);
    assert!(round_sites(&summary, 1, "directive_visibility_unknown") > 0, "{tag}: {summary:?}");
    assert!(get_u64(&summary, "pins_added").is_some_and(|n| n > 0), "{tag}: {summary:?}");
    assert!(!patch.contains("+using namespace ::acme"), "{tag}: {patch}");
    assert!(patch.contains("+namespace acme { int independent()"), "{tag}: {patch}");
}

#[test]
fn wp458_whole_nomination_retargets_for_qualified_nested_uses() {
    for (tag, owner, user) in [
        ("wp458-one", NESTED, USER),
        (
            "wp458-two",
            "namespace legacy { namespace sys::fs { int moved(){return 7;} } }\n",
            "int main(){return sys::fs::moved()-7;}\n",
        ),
    ] {
        let (patch, summary) =
            checked(tag, &[("a.cpp", &format!("{owner}{DIRECTIVE}{user}"))], &["a.cpp"]);
        assert_eq!(round_sites(&summary, 1, "directive_visibility_unknown"), 0, "{summary:?}");
        assert_eq!(get_u64(&summary, "pins_added"), Some(0), "{summary:?}");
        assert!(patch.contains("+using namespace ::acme;\n"), "{tag}: {patch}");
        assert!(patch.contains("+namespace acme "), "{tag}: {patch}");
        assert!(!patch.contains("+int main()"), "{tag}: {patch}");
    }
}

#[test]
fn wp458_stayer_after_the_directive_prevents_a_whole_rename() {
    refused(
        "wp458-late",
        &format!("{NESTED}{DIRECTIVE}#include \"dep/late.h\"\n{OTHER}{USER}"),
        "namespace legacy { namespace sys { int stays(); } }\n",
    );
}

#[test]
fn wp458_ambiguous_old_nomination_is_not_an_absence_certificate() {
    // The original direct legacy hides both imports. In the projection,
    // removing that direct opening leaves two distinct lookup results.
    refused(
        "wp458-ambiguous",
        &format!(
            "namespace A {{ namespace legacy {{}} }}\nnamespace B {{ namespace legacy {{}} }}\n\
             using namespace A;\nusing namespace B;\n{NESTED}using namespace ::legacy;\n{OTHER}{USER}"
        ),
        "",
    );
}

#[test]
fn wp458_inline_nominee_keeps_its_refusal() {
    refused(
        "wp458-inline",
        &format!(
            "namespace legacy {{ inline namespace Detail {{ namespace sys {{ int moved() {{ return 7; }} }} }} }}\n\
             using namespace legacy::Detail;\n{OTHER}{USER}"
        ),
        "",
    );
}

/// A complete projection in one observer cannot clear the other reader's pins.
#[test]
fn wp458_a_shared_nomination_needs_each_readers_certificate() {
    let (patch, summary) = checked(
        "wp458-shared",
        &[
            (
                "common.h",
                "#pragma once\nnamespace legacy { namespace sys { inline int moved() { return 7; } } }\nusing namespace legacy;\n",
            ),
            ("dep/late.h", "namespace legacy { namespace sys { int stays(); } }\n"),
            (
                "a.cpp",
                "#include \"common.h\"\nint a() { return sys::moved(); }\nnamespace legacy { int first() { return 1; } }\n",
            ),
            (
                "b.cpp",
                "#include \"common.h\"\n#include \"dep/late.h\"\nint b() { return sys::moved(); }\nnamespace legacy { int second() { return 2; } }\n",
            ),
        ],
        &["a.cpp", "b.cpp"],
    );
    assert_eq!(round_sites(&summary, 1, "directive_visibility_unknown"), 1, "{summary:?}");
    assert_eq!(get_u64(&summary, "pins_added"), Some(1), "{summary:?}");
    assert!(patch.contains("+using namespace legacy;"), "{patch}");
    assert!(!patch.contains("+using namespace ::acme;"), "{patch}");
    assert!(patch.contains("+namespace acme { int first()"), "{patch}");
    assert!(patch.contains("+namespace acme { int second()"), "{patch}");
}
