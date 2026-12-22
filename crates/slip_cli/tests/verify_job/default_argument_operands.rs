//! Pending defaults on an explicit specialisation with its own operand unit.
use super::default_arguments::rename;
use super::{
    FindingKind, KeyKind, Rule, Shard, Status, Tree, VerdictKind, declared_of, kind, rename_ns,
    write,
};

const PENDING: &str = "unaccounted ParamData/flags-default-arg-pending";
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

/// Require both digests on both findings. An absent unit is a different
/// failure from an unequal row on a matched key.
fn pair(v: &Shard, owner: &str, changed: Option<&str>) {
    assert_eq!(v.outcome.status, Status::Ok, "{:?}", v.outcome);
    assert_eq!(kind(v), VerdictKind::Mismatch);
    let findings = &v.verdict.as_ref().unwrap().findings;
    let operands = format!("{owner}::<operands>");
    for (kind, name) in [
        (FindingKind::Indeterminate, owner),
        (FindingKind::DerivedIndeterminate, operands.as_str()),
    ] {
        let f = findings
            .iter()
            .find(|f| f.kind == kind && f.name == name)
            .unwrap_or_else(|| panic!("{name}: {findings:?}"));
        assert!(f.pre.is_some() && f.post.is_some(), "{f:?}");
        assert_eq!(f.pre != f.post, changed == Some(name), "{f:?}");
    }
}

fn pending(name: &str, source: &str, owner: &str) {
    let v = rename(name, source, source);
    pair(&v, owner, None);
    let b = v.by_outcome.unwrap_or_else(|| panic!("{name}: {:?}", v.causes));
    assert_eq!(b.keys, 2);
    assert_eq!(b.waived.len(), 2);
    for (row, kind) in b.waived.iter().zip(["default_argument", "operands"]) {
        assert_eq!(row.cause, "ParamData/flags-default-arg-pending");
        assert_eq!(row.kind, kind);
        assert_eq!(row.keys, 1);
    }
    assert_eq!(b.templates.len(), 1);
    assert_eq!(b.templates[0].name, owner);
    assert_eq!(b.templates[0].keys, 2);
    assert!(v.causes.as_ref().unwrap().not_waived.is_empty());
}

#[test]
fn wp508_sfinae_unused_defaults() {
    pending("sfinae-unused", SFINAE, OWNER);
}

const ONE_DEFAULT: &str = "int use() { return M::make(PM{}, false); }";

#[test]
fn wp508_sfinae_one_pending_default() {
    pending("sfinae-partial", &format!("{SFINAE}\n{ONE_DEFAULT}"), OWNER);
}

#[test]
fn wp508_sfinae_both_defaults_used() {
    let source = format!("{SFINAE}\nint use() {{ return M::make(PM{{}}); }}");
    let v = rename("sfinae-used", &source, &source);
    assert_eq!(v.outcome.status, Status::Ok, "{:?}", v.outcome);
    assert_eq!(kind(&v), VerdictKind::Verified, "{:?}", v.causes);
}

#[test]
fn wp508_sfinae_rename_switches_the_primary_and_its_default() {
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
fn wp508_sfinae_pending_default_cannot_hide_a_changed_operand() {
    // The selected function changes inside decltype, but both return int.
    let source = SFINAE
        .replace("void fresh(long)", "int fresh(long)")
        .replace("return 2*a+b;", "using R = decltype(fresh(PM{})); return 2*a+b;");
    changed_operand(&rename("sfinae-operand", &source, &source));
}

fn changed_operand(v: &Shard) {
    pair(v, OWNER, Some(OPERANDS));
    assert!(v.by_outcome.is_none());
    unwaived(v, "r2", "operands", PENDING);
}

#[test]
fn wp508_sfinae_owner_with_a_second_cause() {
    // Materialise both defaults first to expose the VLA cause on its own.
    // Leaving them pending must not mask that cause on the owner or its operands.
    let source = SFINAE.replace("return 2*a+b;", "int x[a+1]; return sizeof(x);");
    let used = format!("{source}\nint use() {{ return M::make(PM{{}}); }}");
    for (name, s, cause) in [
        ("sfinae-vla", &used, "unsupported TypeView/VariableArray"),
        ("sfinae-vla-pending", &source, PENDING),
    ] {
        let v = rename(name, s, s);
        assert_eq!(v.outcome.status, Status::Ok, "{:?}", v.outcome);
        assert_eq!(kind(&v), VerdictKind::Mismatch);
        assert!(v.by_outcome.is_none());
        unwaived(&v, "r1", "indeterminate", cause);
        unwaived(&v, "r2", "operands", cause);
    }
}

fn unwaived(v: &Shard, rule: &str, kind: &str, cause: &str) {
    let rows = &v.causes.as_ref().unwrap().not_waived;
    assert!(
        rows.iter().any(|r| r.rule == rule && r.kind == kind && r.cause == cause && r.keys == 1),
        "{rows:?}"
    );
}

#[test]
fn wp508_sfinae_member_of_a_class_template() {
    let member = SFINAE
        .replace(
            "template<class T> enable_if_t< cond",
            "template<class U> struct Box {\n  template<class T> enable_if_t< cond",
        )
        .replace(
            "template<> inline int make<PM>",
            "};\n  template<> template<> inline int Box<int>::make<PM>",
        );
    pending("sfinae-member", &member, "M::Box<int>::make<PM>(PM &&, bool, bool)");
}

#[test]
fn wp508_sfinae_different_primary_with_both_defaults_pending() {
    let source = SFINAE.replace("value = true", "value = __is_same(decltype(fresh(T{})), int)");
    let v = rename("sfinae-unused-switch", &source, &source);
    assert_eq!(v.outcome.status, Status::Ok, "{:?}", v.outcome);
    assert_eq!(kind(&v), VerdictKind::Mismatch);
    assert!(v.by_outcome.is_none());
    // The uncalled specialisations have the same printed name, but
    // distinct keys. Each owner and operand is present on one side only.
    let findings = &v.verdict.as_ref().unwrap().findings;
    for name in [OWNER, OPERANDS] {
        for pre in [true, false] {
            assert!(
                findings
                    .iter()
                    .any(|f| f.name == name && f.pre.is_some() == pre && f.post.is_some() != pre),
                "{findings:?}"
            );
        }
    }
}

#[test]
fn wp508_sfinae_pending_slot_on_only_one_side() {
    let partial = format!("{SFINAE}\n{ONE_DEFAULT}");
    let passed = format!("{SFINAE}\nint use() {{ return M::make(PM{{}}, false, false); }}");
    for (name, pre, post) in [("sfinae-pre", &partial, &passed), ("sfinae-post", &passed, &partial)]
    {
        let v = rename(name, pre, post);
        pair(&v, OWNER, Some(OWNER));
        assert!(v.by_outcome.is_none());
        unwaived(&v, "r1", "indeterminate", PENDING);
        unwaived(&v, "r2", "operands", PENDING);
    }
}

#[test]
fn wp508_sfinae_diagnosed_post_image() {
    for (name, suffix) in
        [("sfinae-error", "static_assert(false);"), ("sfinae-incomplete", "struct Incomplete {")]
    {
        let v = rename(name, SFINAE, &format!("{SFINAE}\n{suffix}"));
        assert_eq!(v.outcome.status, Status::Diagnosed);
        assert!(v.outcome.errors > 0);
        assert!(v.by_outcome.is_none());
    }
}

#[test]
fn wp508_sfinae_operand_with_a_second_cause() {
    // The VLA occurs only inside a decltype operand. Materialise both
    // defaults to see its own cause without the inherited one first.
    let source =
        SFINAE.replace("return 2*a+b;", "using R = decltype(sizeof(int[a+1])); return 2*a+b;");
    let used = format!("{source}\nint use() {{ return M::make(PM{{}}); }}");
    let v = rename("sfinae-operand-vla", &used, &used);
    assert_eq!(v.outcome.status, Status::Ok);
    assert_eq!(kind(&v), VerdictKind::Mismatch);
    assert!(v.by_outcome.is_none());
    let findings = &v.verdict.as_ref().unwrap().findings;
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].name, OPERANDS);
    unwaived(&v, "r2", "operands", "unsupported TypeView/VariableArray");

    let v = rename("sfinae-operand-vla-pending", &source, &source);
    pair(&v, OWNER, None);
    assert!(v.by_outcome.is_none());
    unwaived(&v, "r2", "operands", PENDING);
}

#[test]
fn wp508_sfinae_operand_needs_its_own_qualified_owner() {
    // The trailing default now calls ::fresh(int) by ADL. Its owner
    // changes while the first default stays pending and its operand is equal.
    let one = SFINAE
        .replace("void fresh(long)", "long fresh(long)")
        .replace("b = false", "b = fresh(T{})");
    let two = one.replace("struct PM", "struct QM {}; struct PM").replace(
        "return 2*a+b; }",
        "return 2*a+b; }
            template<> inline int make<QM>(QM&&, bool a, bool b) { return 2*a+b; }",
    );
    for (name, source, other) in [
        ("sfinae-one-owner", &one, None),
        ("sfinae-two-owners", &two, Some("M::make<QM>(QM &&, bool, bool)")),
    ] {
        let s = format!("{source}\n{ONE_DEFAULT}");
        let v = rename(name, &s, &s);
        pair(&v, OWNER, Some(OWNER));
        assert!(v.by_outcome.is_none());
        if let Some(other) = other {
            pair(&v, other, None);
        }
        // Exactly one operand must still be refused even beside QM.
        unwaived(&v, "r4", "default_argument", PENDING);
        unwaived(&v, "r2", "operands", PENDING);
    }
}

#[test]
fn wp508_sfinae_condition_changes_lookup_on_the_same_primary() {
    // Both overloads return int, so the predicate stays true.
    let s = SFINAE
        .replace("void fresh(long)", "int fresh(long)")
        .replace("cond<T>::value", "__is_same(decltype(fresh(T{})), int)");
    changed_operand(&rename("sfinae-condition", &s, &s));
}

#[test]
fn wp508_sfinae_operand_on_a_second_declaration() {
    let s = SFINAE
        .replace("void fresh(long)", "int fresh(long)")
        .replace(
            "template<> inline int make<PM>",
            "template<> int make<PM>(PM&&, bool, bool);
            template<> inline int make<PM>",
        )
        .replace("return 2*a+b;", "using R = decltype(fresh(PM{})); return 2*a+b;");
    changed_operand(&rename("sfinae-redecl", &s, &s));
}

#[test]
fn wp508_sfinae_operand_in_an_alias_template_argument() {
    let s = SFINAE
        .replace(
            "void fresh(long)",
            "int fresh(long);
        template<class T> using Alias = T",
        )
        .replace("inline int make<PM>", "inline Alias<decltype(fresh(PM{}))> make<PM>");
    changed_operand(&rename("sfinae-alias-template", &s, &s));
}

#[test]
fn wp508_sfinae_renamed_alias_is_shadowed_in_the_return_type() {
    // After the rename, M::After shadows ::After. Both pick
    // overloads return int, so only the operand reveals the change.
    let s = SFINAE
        .replace("void fresh(long);", "using After = long; int pick(long); int pick(int);")
        .replace("inline int make<PM>", "inline decltype(pick(Before{})) make<PM>");
    let pre = format!("using Before = int;\n{s}");
    let tree = Tree::new("sfinae-alias", &[("a.cpp", &pre)]);
    let o = tree.observer();
    let m = tree.map(&o);
    assert_eq!(m.outcome.status, Status::Ok, "{:?}", m.outcome);
    write(&tree.post.join("a.cpp"), &pre.replace("Before", "After"));
    let rule = Rule { kind: KeyKind::Alias, ..rename_ns("After", "Before") };
    let params = tree.params(declared_of(&tree, rule, &[]));
    let v = tree.verify_with(&o, &params).unwrap();
    changed_operand(&v);
    assert_eq!(v.rule_use.unwrap().uses[0].via, 1);
}
