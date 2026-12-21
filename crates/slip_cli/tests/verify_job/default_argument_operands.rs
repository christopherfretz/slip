//! Pending defaults on an explicit specialisation with its own operand unit.
use super::default_arguments::rename;
use super::{FindingKind, Status, VerdictKind, kind};

const OWNER: &str = "M::make<PM>(PM &&, bool, bool)";
const OPERANDS: &str = "M::make<PM>(PM &&, bool, bool)::<operands>";

/// The dependent return type gives this declaration an operand unit. As in
/// LoopPassManager.h, the explicit specialisation supplies no defaults.
const SFINAE: &str = "struct PM { operator int() const; };
namespace M {
  void fresh(long);
  template<class T> struct cond { static constexpr bool value = true; };
  template<bool, class T> struct enable_if {};
  template<class T> struct enable_if<true, T> { using type = T; };
  template<bool B, class T> using enable_if_t = typename enable_if<B, T>::type;
  template<class T> enable_if_t< cond<T>::value, int> make(T&&, bool a = true, bool b = false);
  template<class T> enable_if_t<!cond<T>::value, int> make(T&&, bool a = false, bool b = false);
  template<> inline int make<PM>(PM&&, bool a, bool b) { return 2*a+b; }
}";

fn pending(name: &str, call: &str) {
    let source = format!("{SFINAE}\n{call}");
    let v = rename(name, &source, &source);
    assert_eq!(v.outcome.status, Status::Ok, "{:?}", v.outcome);
    assert_eq!(kind(&v), VerdictKind::Mismatch);
    let findings = &v.verdict.as_ref().unwrap().findings;
    for (kind, name) in
        [(FindingKind::Indeterminate, OWNER), (FindingKind::DerivedIndeterminate, OPERANDS)]
    {
        assert!(
            findings.iter().any(|f| f.kind == kind && f.name == name && f.pre == f.post),
            "{findings:?}"
        );
    }
    let b = v.by_outcome.unwrap_or_else(|| panic!("{name}: {:?}", v.causes));
    assert_eq!(b.keys, 2);
}

#[test]
fn wp486_sfinae_unused_defaults() {
    pending("sfinae-unused", "");
}

#[test]
fn wp486_sfinae_one_pending_default() {
    pending("sfinae-partial", "int use() { return M::make(PM{}, false); }");
}

#[test]
fn wp486_sfinae_both_defaults_used() {
    let source = format!("{SFINAE}\nint use() {{ return M::make(PM{{}}); }}");
    let v = rename("sfinae-used", &source, &source);
    assert_eq!(v.outcome.status, Status::Ok, "{:?}", v.outcome);
    assert_eq!(kind(&v), VerdictKind::Verified, "{:?}", v.causes);
}

#[test]
fn wp486_sfinae_rename_switches_the_primary_and_its_default() {
    // ADL changes fresh(PM{}) from M::fresh(long) to ::fresh(int).
    // The call then takes true for a from the other primary.
    let dependent = SFINAE.replace("value = true", "value = __is_same(decltype(fresh(T{})), int)");
    let source = format!("{dependent}\nint use() {{ return M::make(PM{{}}); }}");
    let v = rename("sfinae-switch", &source, &source);
    assert_eq!(v.outcome.status, Status::Ok, "{:?}", v.outcome);
    assert_eq!(kind(&v), VerdictKind::Mismatch);
    assert!(v.by_outcome.is_none());
    let findings = &v.verdict.as_ref().unwrap().findings;
    for expected in [FindingKind::Removed, FindingKind::Added] {
        assert!(findings.iter().any(|f| f.kind == expected && f.name == OWNER), "{findings:?}");
    }
    assert!(findings.iter().any(|f| f.name == "use()" && f.pre != f.post), "{findings:?}");
}

#[test]
fn wp486_sfinae_pending_default_cannot_hide_a_changed_operand() {
    // The selected function changes inside decltype, but both return int.
    let source = SFINAE
        .replace("void fresh(long)", "int fresh(long)")
        .replace("return 2*a+b;", "using R = decltype(fresh(PM{})); return 2*a+b;");
    let v = rename("sfinae-operand", &source, &source);
    assert_eq!(v.outcome.status, Status::Ok, "{:?}", v.outcome);
    assert_eq!(kind(&v), VerdictKind::Mismatch);
    assert!(v.by_outcome.is_none());
    let findings = &v.verdict.as_ref().unwrap().findings;
    assert!(findings.iter().any(|f| f.name == OWNER && f.pre == f.post), "{findings:?}");
    assert!(findings.iter().any(|f| f.name == OPERANDS && f.pre != f.post), "{findings:?}");
}

#[test]
fn wp486_sfinae_owner_with_a_second_cause() {
    // Materialise both defaults first to expose the VLA cause on its own.
    // Leaving them pending must not mask that cause on the owner or its operands.
    let source = SFINAE.replace("return 2*a+b;", "int x[a+1]; return sizeof(x);");
    let used = format!("{source}\nint use() {{ return M::make(PM{{}}); }}");
    for (name, s, cause) in [
        ("sfinae-vla", &used, "unsupported TypeView/VariableArray"),
        ("sfinae-vla-pending", &source, "unaccounted ParamData/flags-default-arg-pending"),
    ] {
        let v = rename(name, s, s);
        assert_eq!(v.outcome.status, Status::Ok, "{:?}", v.outcome);
        assert_eq!(kind(&v), VerdictKind::Mismatch);
        assert!(v.by_outcome.is_none());
        let causes = v.causes.unwrap();
        assert!(
            causes
                .not_waived
                .iter()
                .any(|n| n.rule == "r1" && n.kind == "indeterminate" && n.cause == cause),
            "{causes:?}"
        );
        assert!(
            causes.not_waived.iter().any(|n| n.kind == "operands" && n.cause == cause),
            "{causes:?}"
        );
    }
}
