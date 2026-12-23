//! A global rename leaves the written default and definition-context lookup
//! unchanged. At instantiation ADL finds the new overload through global A.
use super::default_arguments::{rename, waived};
use super::oracle::image::clang_only;
use super::{FindingKind, Status, VerdictKind, kind};

// M::fresh hides ::fresh at definition. At instantiation ::fresh(int) wins
// over M::fresh(long), and the chosen overload can throw.
const DEFAULT: &str = "struct A { operator int() const noexcept { return 0; } };
namespace M {
  long fresh(long) noexcept;
  template<class T> long f(T, long b = fresh(T{})) noexcept { return b; }
  template<> long f<A>(A, long b) noexcept { return b; }
}";

fn changed(name: &str, source: &str) {
    let v = rename(name, source, source);
    assert_eq!(v.outcome.status, Status::Ok, "{name}: {:?}", v.outcome);
    assert_eq!(kind(&v), VerdictKind::Mismatch, "{name}: {:?}", v.verdict);
    assert!(v.by_outcome.is_none(), "{name}");
    let findings = v.verdict.unwrap().findings;
    assert!(
        findings.iter().any(|f| f.kind == FindingKind::Changed
            && f.name == "M::f<A>(A, long)"
            && f.pre != f.post),
        "{name}: {findings:?}"
    );
}

fn ambiguous(name: &str, use_site: &str) {
    // With two equally good matches the post-image must diagnose the use.
    let base = DEFAULT.replace("fresh(long)", "fresh(int)");
    let s = format!("{base}\n{use_site}");
    let v = rename(name, &s, &s);
    assert_eq!(v.outcome.status, Status::Diagnosed, "{name}: {:?}", v.outcome);
    assert!(v.outcome.errors > 0);
    assert!(v.outcome.message.contains("call to 'fresh' is ambiguous"), "{:?}", v.outcome);
    assert!(v.by_outcome.is_none());
}

#[test]
fn wp486_unused_adl_default() {
    waived("adl-unused", DEFAULT);
}

#[test]
fn wp486_evaluated_call_with_adl_change() {
    changed("adl-call", &format!("{DEFAULT}\nlong use() {{ return M::f(A{{}}); }}"));
}

#[test]
fn wp486_noexcept_operand_with_adl_change() {
    changed("adl-noexcept", &format!("{DEFAULT}\nint use() {{ return noexcept(M::f(A{{}})); }}"));
}

#[test]
fn wp486_noexcept_specifier_with_adl_change() {
    changed(
        "adl-noexcept-spec",
        &format!(
            "{DEFAULT}\nvoid g() noexcept(noexcept(M::f(A{{}}))) {{}}\nint use() {{ return noexcept(g()); }}"
        ),
    );
}

#[test]
fn wp486_nsdmi_with_adl_change() {
    changed("adl-nsdmi", &format!("{DEFAULT}\nstruct B {{ long x = M::f(A{{}}); }};"));
}

#[test]
fn wp486_decltype_operand_with_adl_change() {
    let source = format!("{DEFAULT}\nusing R = decltype(M::f(A{{}}));");
    // Isolate decltype before a second use could instantiate the default.
    changed("adl-decltype", &source);
    changed(
        "adl-decltype-noexcept",
        &format!("{source}\nint use() {{ return noexcept(M::f(A{{}})); }}"),
    );
}

#[test]
fn wp486_sizeof_operand_ambiguous_default() {
    ambiguous("amb-sizeof", "unsigned long use() { return sizeof(M::f(A{})); }");
}

#[test]
fn wp486_requires_operand_ambiguous_default() {
    ambiguous(
        "amb-requires",
        "constexpr bool k = requires { M::f(A{}); };\nint use() { return k; }",
    );
}

/// The specialisation is declared, used, then defined: the use's default
/// lands on one redeclaration while the definition is another.
const REDECL: &str = "struct A { operator int() const noexcept { return 0; } };
namespace M {
  long fresh(long) noexcept;
  template<class T> long f(T, long b = fresh(T{})) noexcept;
  template<> long f<A>(A, long b) noexcept;
}
long use() { return M::f(A{}); }
template<> long M::f<A>(A, long b) noexcept { return b; }";

#[test]
fn wp486_use_between_redeclarations_with_adl_change() {
    changed("adl-redecl", REDECL);
}

#[test]
fn wp486_noexcept_between_redeclarations_with_adl_change() {
    changed(
        "adl-redecl-noexcept",
        &REDECL.replace("return M::f(A{});", "return noexcept(M::f(A{}));"),
    );
}

#[test]
fn wp508_clang_selects_the_template_with_the_materialised_default() {
    let _attribute = clang_only("`enable_if`");
    let source = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/common/wp508_enable_if.cpp");
    let result = super::oracle::oracle()
        .build()
        .args(["-std=c++20", "-fsyntax-only"])
        .arg(source)
        .output()
        .unwrap();
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
}

#[test]
fn wp508_enable_if_default_changes_selection_under_adl() {
    let source = r#"struct PM { operator int() const { return 0; } };
        namespace M {
            char fresh(long) { return 0; }
            template<class T> int f(T, int x = sizeof(fresh(T{})))
                __attribute__((enable_if(x == 1, ""))) { return 1; }
            inline int f(...) { return 2; }
        }
        int use() { return M::f(PM{}); }"#;
    let v = rename("enable-if-adl", source, source);
    assert_eq!(v.outcome.status, Status::Ok, "{:?}", v.outcome);
    assert_eq!(kind(&v), VerdictKind::Mismatch, "{:?}", v.verdict);
    assert!(v.by_outcome.is_none());
}
