//! Review probes (WP-466 round 3). Not for landing as-is.
use super::*;

fn dump(tag: &str, src: &str, extra: &[(&str, &str)]) -> (Value, String) {
    let root = test_root(tag);
    let summary = run_with_options(&root, "3", src, "", extra, &["--site-ladders"]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let r = report(&summary);
    let kinds: Vec<_> = rows(r, "repairs")
        .iter()
        .map(|x| {
            format!(
                "{}@{}..{} r{} keys={}",
                get_str(x, "kind").unwrap_or("?"),
                get_u64(x, "lo").unwrap_or(0),
                get_u64(x, "hi").unwrap_or(0),
                get_u64(x, "verify_round").unwrap_or(99),
                get_field(x, "keys").and_then(Value::as_array).map_or(0, |a| a.len())
            )
        })
        .collect();
    eprintln!(
        "PROBE {tag}: stop={:?} repairs={kinds:?}\nPATCH:\n{patch}",
        get_str(&summary, "stop_reason")
    );
    (summary, patch)
}

/// The class is declared in a header, its member is defined out of line in
/// the .cpp (another opening, another file). A wrap in the header is allowed
/// ("text in another opening is independent"). The pass must still end
/// refusal_free and move the unrelated functions.
#[test]
fn zz_wp466_wrap_with_out_of_line_member_in_another_file() {
    let h = "namespace acme { using S=int; }
namespace legacy { struct S { int get() const; }; }
namespace legacy { inline int hother(){return 1;} }
";
    let src = "#include \"h.h\"
namespace legacy { int S::get() const { return 0; } }
namespace legacy { int other(){return 0;} }
int main(){return legacy::other() + legacy::S().get() + legacy::hother() - 1;}
";
    let (summary, patch) = dump("zz304r3-xfile", src, &[("h.h", h)]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{patch}");
    assert!(patch.contains("acme { int other()"), "{patch}");
}

/// Same, with the out-of-line definition in the SAME opening as an
/// unrelated function (the .cpp opening).
#[test]
fn zz_wp466_wrap_with_out_of_line_member_in_another_file_shared_opening() {
    let h = "namespace acme { using S=int; }
namespace legacy { struct S { int get() const; }; }
namespace legacy { inline int hother(){return 1;} }
";
    let src = "#include \"h.h\"
namespace legacy { int S::get() const { return 0; } int other(){return 0;} }
int main(){return legacy::other() + legacy::S().get() + legacy::hother() - 1;}
";
    let (summary, patch) = dump("zz304r3-xfile-shared", src, &[("h.h", h)]);
    assert_ne!(get_str(&summary, "stop_reason"), Some("verify_rejected"), "{patch}");
    assert!(patch.contains("acme { inline int hother()"), "{patch}");
}

/// A class template with an explicit specialisation in the same opening
/// (a physical tie: the specialisation follows its primary).
#[test]
fn zz_wp466_wrap_of_a_primary_with_its_specialisation_in_the_opening() {
    let src = "namespace acme { int B; }
namespace legacy { template<class T> struct B { int v; }; template<> struct B<int> { int w; }; int other(){return 0;} }
namespace legacy { int third(){return 0;} }
int main(){ legacy::B<int> b{1}; return legacy::other() + legacy::third() + b.w - 1; }
";
    let (summary, patch) = dump("zz304r3-spec", src, &[]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{patch}");
    assert!(patch.contains("acme { int third()"), "{patch}");
}

/// Two tags in one opening, each needing its own wrap. Part (b) withdraws a
/// wrap on ANY refutation inside its opening; the two wraps must not keep
/// withdrawing each other.
#[test]
fn zz_wp466_two_wraps_in_one_opening() {
    let src = "namespace acme { using S=int; using T=int; }
namespace legacy { struct S {int a;}; struct T {int b;}; int other(){return 0;} }
int main(){ return legacy::other() + legacy::S{0}.a + legacy::T{0}.b; }
";
    let (summary, patch) = dump("zz304r3-two", src, &[]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{patch}");
    assert!(patch.contains("int other()"), "{patch}");
}

/// Wrap control for the two-wrap case: only one tag clashes.
#[test]
fn zz_wp466_one_wrap_control() {
    let src = "namespace acme { using S=int; }
namespace legacy { struct S {int a;}; struct T {int b;}; int other(){return 0;} }
int main(){ return legacy::other() + legacy::S{0}.a + legacy::T{0}.b; }
";
    let (summary, patch) = dump("zz304r3-one", src, &[]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{patch}");
}

/// The out-of-line definition sits right after the class (contiguous). A
/// single wrap around both rows would keep other() moving; today the wrap is
/// not offered and nothing moves.
#[test]
fn zz_wp466_contiguous_out_of_line_member_could_be_wrapped() {
    let src = "namespace acme { using S=int; }
namespace legacy { struct S { int get() const; }; int S::get() const { return 0; } int other(){return 0;} }
int main(){return legacy::other();}
";
    let (summary, patch) = dump("zz304r3-contig", src, &[]);
    assert!(patch.contains("acme { int other()") || patch.contains("namespace acme { int other"), "stop {:?}: {patch}", get_str(&summary, "stop_reason"));
}
