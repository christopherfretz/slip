//! Review probes (WP-471 attack 1): a proposed spelling for a formerly
//! refused site must never be published when it binds a different entity.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;


#[test]
fn zz_review_refused_dependent_call_in_a_macro_argument() {
    // `using acme = Other` makes the unrooted `acme::pick` bind Other::pick.
    let source = "namespace legacy { template<class T> int pick(T a) {return a;} }
struct Other { template<class T> static int pick(T) {return 5;} };
#define ID(x) x
template<class T> int call(T a) { using acme=Other; return ID(legacy::pick(a)); }
int main(){return call(0);}
";
    let root = test_root("zz-review-471-macro-arg");
    let summary = run_with_options(&root, "10", source, "", &[], &["--site-ladders"]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let result = report(&summary);
    eprintln!("stop={:?} classes={:?}", get_str(&summary, "stop_reason"), result.get("counts"));
    eprintln!("{patch}");
    assert!(!patch.contains("ID(acme::pick"), "wrong binding published: {patch}");
    if get_str(&summary, "stop_reason") == Some("refusal_free") {
        wp343_compile_image("zz-review-471-macro-arg", &root.join("src"), &root.join("vfs.json"), &["m.cpp"], &patch);
    }
}

#[test]
fn zz_review_refused_dependent_call_meets_an_existing_better_overload() {
    // A read-only acme::pick(int) is a better match than the moved template
    // for call(0): `acme::pick(a)` would silently call it.
    let files = [("dep/acme.h", "namespace acme { inline int pick(int) { return 7; } }\n")];
    let source = "#include \"dep/acme.h\"
namespace legacy { template<class T> int pick(T a) {return a;} }
template<class T> int call(T a) { return legacy::pick(a); }
int main(){return call(0);}
";
    let root = test_root("zz-review-471-overload");
    let summary = run_with_options(&root, "10", source, "", &files, &["--site-ladders"]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let result = report(&summary);
    eprintln!("stop={:?} classes={:?}", get_str(&summary, "stop_reason"), result.get("counts"));
    eprintln!("{patch}");
    assert!(!patch.contains("acme::pick(a)"), "call rebinds to the existing acme::pick(int): {patch}");
    let _ = rows(result, "sites").len();
}
