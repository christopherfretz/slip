//! Review probes for WP-384 (Kiln WP-4996 `VarInit` / `ConstexprBody` keys).
use super::*;

/// A `noexcept` probe whose functor type comes through `T::X`: with
/// `n::S::X` renamed away, `T::X` binds the inherited `Base::X`, whose
/// `operator()` is `noexcept` where `n::S::X`'s is not, so `b` changes
/// value. Kiln keys no `ConstexprBody` here (the declval argument is
/// dependent); the wrong image must still not verify.
const CB_DEP: &str = "struct Base { struct X { int m; void operator()(int) const noexcept; }; };
    namespace NS { struct S : Base { struct MEMBER { int m; void operator()(int) const; }; }; }
    template <class T> T &&declval() noexcept;
    template <class T> constexpr bool nt() {
        return noexcept(declval<const typename T::X &>()(declval<int>()));
    }
    constexpr bool b = nt<NS::S>();";

#[test]
fn zz_wp384_constexpr_body_wrong_binding_does_not_verify() {
    let (moved, renamed) = rules();
    let pre = image(&CB_DEP.replace("NS", "n").replace("MEMBER", "X"), &RuleTable::empty(), false);
    let control = image(&CB_DEP.replace("NS", "m").replace("MEMBER", "X"), &moved, false);
    let wrong = image(&CB_DEP.replace("NS", "n").replace("MEMBER", "h"), &renamed, false);
    eprintln!("pre facts {:?}\nwrong facts {:?}", pre.facts, wrong.facts);
    eprintln!("pre causes {:?}\nwrong causes {:?}", pre.output.causes, wrong.output.causes);
    eprintln!("control {:?}", compare(&pre, &control));
    let (kind, findings) = compare(&pre, &wrong);
    eprintln!("wrong verdict {kind:?} {findings:?}");
    assert_ne!(kind, VerdictKind::Verified, "WA: a wrong functor binding verifies");
}

/// R2 as Kiln keys it (`std::__call_is_nothrow`), the functor reached
/// through a class template's `T::X`: Kiln commits a `ConstexprBody` key
/// (account 0) for `call_is_nt<const n::S::X &, const int &>`.
const CB_NESTED: &str = "struct Base { struct X { int m; void operator()(int) const noexcept; }; };
    namespace NS { struct S : Base { struct MEMBER { int m; void operator()(int) const; }; }; }
    template <class T> T &&declval() noexcept;
    template <class Fn, class... Args> constexpr bool call_is_nt() {
        return noexcept(declval<Fn>()(declval<Args>()...));
    }
    template <class T> struct W { static constexpr bool value = call_is_nt<const typename T::X &, const int &>(); };
    constexpr bool b = W<NS::S>::value;";

#[test]
fn zz_wp384_constexpr_body_nested_wrong_binding_does_not_verify() {
    let (moved, renamed) = rules();
    let pre = image(&CB_NESTED.replace("NS", "n").replace("MEMBER", "X"), &RuleTable::empty(), false);
    let control = image(&CB_NESTED.replace("NS", "m").replace("MEMBER", "X"), &moved, false);
    let wrong = image(&CB_NESTED.replace("NS", "n").replace("MEMBER", "h"), &renamed, false);
    eprintln!("N pre facts {:?}\nN wrong facts {:?}", pre.facts, wrong.facts);
    eprintln!("N pre causes {:?}\nN wrong causes {:?}", pre.output.causes, wrong.output.causes);
    eprintln!("N control {:?}", compare(&pre, &control));
    let (kind, findings) = compare(&pre, &wrong);
    eprintln!("N wrong verdict {kind:?} {findings:?}");
    assert_ne!(kind, VerdictKind::Verified, "WA: a wrong functor binding verifies");
}

/// [`CB_NESTED`] with both functors `noexcept`: the value stays, only the
/// binding of `T::X` (and so of `operator()`) changes.
#[test]
fn zz_wp384_constexpr_body_nested_same_value_wrong_binding_does_not_verify() {
    let (moved, renamed) = rules();
    let src = CB_NESTED.replace("void operator()(int) const;", "void operator()(int) const noexcept;");
    let pre = image(&src.replace("NS", "n").replace("MEMBER", "X"), &RuleTable::empty(), false);
    let control = image(&src.replace("NS", "m").replace("MEMBER", "X"), &moved, false);
    let wrong = image(&src.replace("NS", "n").replace("MEMBER", "h"), &renamed, false);
    eprintln!("V pre facts {:?}\nV wrong facts {:?}", pre.facts, wrong.facts);
    eprintln!("V control {:?}", compare(&pre, &control));
    let (kind, findings) = compare(&pre, &wrong);
    eprintln!("V wrong verdict {kind:?} {findings:?}");
    assert_eq!(compare(&pre, &control).0, VerdictKind::Verified);
    assert_ne!(kind, VerdictKind::Verified, "WA: a wrong functor binding verifies");
}
