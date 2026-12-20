//! Review probes (WP-466 round 2). Not for landing as-is.
use super::*;

fn dump(tag: &str, src: &str) -> (Value, String) {
    let root = test_root(tag);
    let summary = run_with_options(&root, "3", src, "", &[], &["--site-ladders"]);
    let r = report(&summary).clone();
    eprintln!("stop={:?} judge_rounds={:?}", get_str(&summary, "stop_reason"), get_u64(&r, "judge_rounds"));
    for row in rows(&r, "repairs") {
        eprintln!("repair {row:?}");
    }
    for row in rows(&r, "pins") {
        eprintln!("pin {row:?}");
    }
    for row in rows(&r, "sites") {
        eprintln!("site {row:?}");
    }
    for row in rows(&r, "blame") {
        eprintln!("blame {row:?}");
    }
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    eprintln!("patch:\n{patch}");
    (summary, patch)
}

/// A tag whose class has in-class members. The wrap covers the whole written
/// class, so its members' text moves back with it. The other member of the
/// opening should still move.
#[test]
fn zz_wp466_wrap_of_a_class_with_members_keeps_the_opening() {
    let src = "namespace acme { using S=int; }
namespace legacy { struct S { int v; int get() const { return v; } }; int other(){return 0;} }
int main(){return legacy::other();}
";
    let (summary, patch) = dump("zz304-members", src);
    let r = report(&summary);
    let words = patch.split_whitespace().collect::<Vec<_>>().join(" ");
    let kinds: Vec<_> = rows(r, "repairs").iter().map(|x| get_str(x, "kind").unwrap().to_owned()).collect();
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert_eq!(kinds, vec!["wrap".to_owned()], "{kinds:?}");
    assert!(words.contains("namespace acme { int other()"), "{words}");
}

/// Same, with an out-of-line member definition in the same opening.
#[test]
fn zz_wp466_wrap_of_a_class_with_an_out_of_line_member() {
    let src = "namespace acme { using S=int; }
namespace legacy { struct S { int get() const; }; int S::get() const { return 0; } int other(){return 0;} }
int main(){return legacy::other();}
";
    let (summary, _patch) = dump("zz304-outofline", src);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
}

/// The wrapped class has a second written declaration (an out-of-line
/// member definition) in the same opening. The wrap moves only the class
/// row; the opening stays protected; the member definition left in `acme`
/// names `acme::S` and is refuted at a site with no subject. An unrelated
/// function in a SEPARATE opening should still move (a hard pin of S would
/// undo only S's opening).
#[test]
fn zz_wp466_wrap_leaves_an_out_of_line_member_behind() {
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
        let (summary, patch) = dump(if inline { "zz304-inl" } else { "zz304-ool" }, src);
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "inline {inline}");
        assert!(patch.contains("return acme::other()"), "inline {inline}: {patch}");
    }
}
