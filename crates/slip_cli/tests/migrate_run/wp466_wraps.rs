use super::*;

fn migrate(tag: &str, src: &str) -> (Value, String) {
    let root = test_root(tag);
    let summary = run_with_options(&root, "3", src, "", &[], &["--site-ladders"]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    (summary, patch)
}

/// A tag whose class has in-class members. The wrap covers the whole written
/// class, so its members' text moves back with it. The other member of the
/// opening should still move.
#[test]
fn wp466_wrap_of_a_class_with_members_keeps_the_opening() {
    let src = "namespace acme { using S=int; }
namespace legacy { struct S { int v; int get() const { return v; } }; int other(){return 0;} }
int main(){return legacy::other();}
";
    let (summary, patch) = migrate("wp466-members", src);
    let r = report(&summary);
    let words = patch.split_whitespace().collect::<Vec<_>>().join(" ");
    let kinds: Vec<_> = rows(r, "repairs").iter().map(|x| get_str(x, "kind")).collect();
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert_eq!(kinds, [Some("wrap")]);
    assert!(words.contains("namespace acme { int other()"), "{words}");
}

/// Same, with an out-of-line member definition in the same opening.
#[test]
fn wp466_incomplete_wrap_falls_through_to_the_pin() {
    let src = "namespace acme { using S=int; }
namespace legacy { struct S { int get() const; }; int S::get() const { return 0; } int other(){return 0;} }
int main(){return legacy::other();}
";
    let (summary, patch) = migrate("wp466-outofline", src);
    assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"));
    assert!(patch.is_empty());
    let repairs = rows(report(&summary), "repairs");
    assert_eq!(get_str(&repairs[0], "kind"), Some("hard_pin"));
    assert!(repairs.iter().all(|r| get_str(r, "kind") != Some("wrap")));
}

/// With the unrelated declaration in a separate opening, it moves whether
/// the class can be wrapped or has to stay by a hard pin.
#[test]
fn wp466_wrap_never_strands_an_independent_opening() {
    for inline in [true, false] {
        let src = if inline {
            "namespace acme { using S=int; }
namespace legacy { struct S { int get() const { return 0; } }; }
namespace legacy { int other(){return 0;} }
int main(){return legacy::other();}
"
        } else {
            "namespace acme { using S=int; }
namespace legacy { struct S { int get() const; }; int S::get() const { return 0; } }
namespace legacy { int other(){return 0;} }
int main(){return legacy::other();}
"
        };
        let (summary, patch) = migrate(if inline { "wp466-inl" } else { "wp466-ool" }, src);
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "inline {inline}");
        let kind = if inline { "wrap" } else { "hard_pin" };
        assert_eq!(get_str(&rows(report(&summary), "repairs")[0], "kind"), Some(kind));
        assert!(patch.contains("return acme::other()"), "inline {inline}: {patch}");
    }
}
