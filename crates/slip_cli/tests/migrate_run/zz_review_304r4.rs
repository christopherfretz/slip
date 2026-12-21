//! Review probes (WP-466 round 4). Not for landing as-is.
use super::*;

fn dump(tag: &str, src: &str, extra: &[(&str, &str)]) -> (Value, String, Vec<String>) {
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
    if !patch.is_empty() {
        let tus: Vec<&str> = std::iter::once("m.cpp").collect();
        let ok = std::panic::catch_unwind(|| {
            wp343_compile_image(tag, &root.join("src"), &root.join("vfs.json"), &tus, &patch)
        })
        .is_ok();
        eprintln!("PROBE {tag}: clang on image: {}", if ok { "OK" } else { "REJECTED" });
        assert!(ok, "{tag}: published image does not compile (WA if verify accepted it): {patch}");
    }
    (summary, patch, kinds)
}

/// A nested namespace (not a keyed written row) between the class and its
/// out-of-line member. One run [S .. S::get] would pull legacy::inner back
/// to the old side while its user is renamed.
#[test]
fn zz_wp466r4_nested_namespace_between_class_and_member() {
    let src = "namespace acme { using S=int; }
namespace legacy { struct S { int get() const; }; namespace inner { int z(){return 0;} } int S::get() const { return 0; } int other(){return 0;} }
int main(){return legacy::other() + legacy::inner::z();}
";
    let (summary, patch, _) = dump("zz304r4-nested", src, &[]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{patch}");
    assert!(patch.contains("acme { int other()") || patch.contains("acme::other"), "{patch}");
}

/// A using-declaration between the class and its out-of-line member.
#[test]
fn zz_wp466r4_using_declaration_between_class_and_member() {
    let src = "namespace acme { using S=int; }
int g(){return 1;}
namespace legacy { struct S { int get() const; }; using ::g; int S::get() const { return 0; } int other(){return 0;} }
int main(){return legacy::other() + legacy::g() - 1;}
";
    let (summary, patch, _) = dump("zz304r4-usingdecl", src, &[]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{patch}");
    assert!(patch.contains("acme::other"), "{patch}");
}

/// An explicit instantiation of an earlier, unrelated template between the
/// class and its out-of-line member.
#[test]
fn zz_wp466r4_explicit_instantiation_between_class_and_member() {
    let src = "namespace acme { using S=int; }
namespace legacy { template<class T> struct X { T t; }; struct S { int get() const; }; template struct X<int>; int S::get() const { return 0; } int other(){return 0;} }
int main(){ legacy::X<int> x{0}; return legacy::other() + x.t; }
";
    let (summary, patch, _) = dump("zz304r4-explinst", src, &[]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{patch}");
    assert!(patch.contains("acme::other"), "{patch}");
}

/// An out-of-line member of a nested class: two closure rows plus the
/// nested definition.
#[test]
fn zz_wp466r4_nested_class_member_out_of_line() {
    let src = "namespace acme { using S=int; }
namespace legacy { struct S { struct N { int f() const; }; int get() const; }; int S::N::f() const { return 1; } int S::get() const { return 0; } int other(){return 0;} }
int main(){return legacy::other() + legacy::S::N{}.f() - 1;}
";
    let (summary, patch, _) = dump("zz304r4-nestedcls", src, &[]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{patch}");
    assert!(patch.contains("acme::other"), "{patch}");
}

/// Out-of-line member defined in a NESTED opening of the same namespace
/// (`namespace legacy { ... namespace legacy::x` is not valid, so use a
/// second opening of legacy after an unrelated mover).
#[test]
fn zz_wp466r4_member_template_out_of_line() {
    let src = "namespace acme { using S=int; }
namespace legacy { struct S { template<class T> int get(T) const; }; template<class T> int S::get(T) const { return 0; } int other(){return 0;} }
int main(){return legacy::other() + legacy::S{}.get(1);}
";
    let (summary, patch, _) = dump("zz304r4-membtmpl", src, &[]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{patch}");
    assert!(patch.contains("acme::other"), "{patch}");
}

/// r3 carry: the contiguous out-of-line member (F5) and primary + specialisation.
#[test]
fn zz_wp466r4_contiguous_out_of_line_member_is_wrapped() {
    let src = "namespace acme { using S=int; }
namespace legacy { struct S { int get() const; }; int S::get() const { return 0; } int other(){return 0;} }
int main(){return legacy::other();}
";
    let (summary, patch, _) = dump("zz304r4-contig", src, &[]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{patch}");
    let w = patch.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(w.contains("namespace acme { int other"), "{patch}");
}

#[test]
fn zz_wp466r4_primary_with_specialisation_in_the_opening() {
    let src = "namespace acme { int B; }
namespace legacy { template<class T> struct B { int v; }; template<> struct B<int> { int w; }; int other(){return 0;} }
namespace legacy { int third(){return 0;} }
int main(){ legacy::B<int> b{1}; return legacy::other() + legacy::third() + b.w - 1; }
";
    let (summary, patch, _) = dump("zz304r4-spec", src, &[]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{patch}");
    let w = patch.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(w.contains("acme { int other()"), "{patch}");
}
