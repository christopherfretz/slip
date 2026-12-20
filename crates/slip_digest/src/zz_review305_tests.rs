//! Review probes for WP-467 (conversion-function name compared by its
//! denoted type): shapes where the written conversion target names a
//! different type or a different substitution, which must keep the digest
//! apart, and respellings that must keep it.

use super::*;

const ZZ_PRELUDE: &str = "namespace n { template<class...> using void_t = void; }\n\
    template<int> using VI = void;\n\
    template<int> struct I {};\n\
    template<class> struct W {};\n\
    template<class, class = int> struct W2 {};\n";

/// The digest and causes of `observe`, whose body names a conversion by
/// `conv` on a dependent object.
fn zz_observe(conv: &str) -> U {
    let source =
        format!("{ZZ_PRELUDE}template<class T> void observe(T t) {{ (void)t.operator {conv}(); }}\n");
    let units = units(&source);
    let (_, u) = units
        .iter()
        .find(|(n, _)| n.contains("observe("))
        .unwrap_or_else(|| panic!("{conv}: {:?}", units.keys()));
    u.clone()
}

fn zz_clean(conv: &str) -> Digest {
    let u = zz_observe(conv);
    assert!(u.causes.is_empty(), "{conv}: {u:?}");
    u.digest
}

/// An elaborated-type-specifier keyword on a dependent name changes what
/// substitution accepts (`struct T::conv` is ill-formed when `T::conv` is a
/// typedef or an enum; `typename T::conv` is not).
#[test]
fn zz_r305_dependent_keyword_differs() {
    let base = zz_clean("typename T::conv *");
    for conv in ["struct T::conv *", "class T::conv *", "enum T::conv *", "union T::conv *"] {
        let u = zz_observe(conv);
        assert!(
            u.digest != base || !u.causes.is_empty(),
            "{conv}: same digest as `typename T::conv *` and no cause: {u:?}"
        );
    }
}

/// Another identifier in a dependent name or its qualifier differs.
#[test]
fn zz_r305_dependent_identifier_differs() {
    assert_ne!(zz_clean("typename T::conv *"), zz_clean("typename T::other *"));
    assert_ne!(zz_clean("typename T::X::type *"), zz_clean("typename T::Y::type *"));
    assert_ne!(zz_clean("typename W<T>::type *"), zz_clean("typename W<T *>::type *"));
    assert_ne!(
        zz_clean("typename T::template R<int> *"),
        zz_clean("typename T::template R<long> *")
    );
}

/// cv and reference on a dependent target differ.
#[test]
fn zz_r305_dependent_cv_differs() {
    let base = zz_clean("typename T::conv &");
    assert_ne!(zz_clean("const typename T::conv &"), base);
    assert_ne!(zz_clean("typename T::conv &&"), base);
    assert_ne!(zz_clean("volatile typename T::conv *"), zz_clean("typename T::conv *"));
}

/// Value arguments: of a class template and of an alias template.
#[test]
fn zz_r305_value_arguments_differ() {
    assert_ne!(zz_clean("W<I<sizeof(T)>> *"), zz_clean("W<I<sizeof(T *)>> *"));
    let base = zz_observe("VI<sizeof(typename T::conv)> *");
    let other = zz_observe("VI<sizeof(typename T::missing)> *");
    assert!(base.digest != other.digest || !other.causes.is_empty(), "{base:?} {other:?}");
}

/// The order of an alias's arguments is kept; a default written out keeps
/// the digest.
#[test]
fn zz_r305_alias_argument_order_and_defaults() {
    assert_ne!(
        zz_clean("n::void_t<typename T::a, typename T::b> *"),
        zz_clean("n::void_t<typename T::b, typename T::a> *")
    );
    assert_eq!(zz_clean("W2<T> *"), zz_clean("W2<T, int> *"));
    assert_ne!(zz_clean("W2<T> *"), zz_clean("W2<T, long> *"));
}

/// A template template parameter's specialisation.
#[test]
fn zz_r305_template_template_parameter() {
    let d = |conv: &str| {
        let source = format!(
            "{ZZ_PRELUDE}template<template<class> class TT, template<class> class UU, class T> \
             void observe(T t) {{ (void)t.operator {conv}(); }}\n"
        );
        let units = units(&source);
        let (_, u) = units.iter().find(|(n, _)| n.contains("observe(")).unwrap();
        assert!(u.causes.is_empty(), "{conv}: {u:?}");
        u.digest
    };
    assert_ne!(d("TT<T> *"), d("UU<T> *"));
    assert_ne!(d("TT<T> *"), d("TT<T *> *"));
    assert_ne!(d("TT<n::void_t<typename T::conv>> *"), d("TT<n::void_t<typename T::missing>> *"));
}

/// The injected class name: equal to the current instantiation written
/// out, different from another specialisation.
#[test]
fn zz_r305_injected_class_name() {
    let d = |conv: &str| {
        let source = format!(
            "template<class T> struct C {{ template<class U> void f(U u) {{ (void)u.operator {conv}(); }} }};\n"
        );
        let units = units(&source);
        let (_, u) = units
            .iter()
            .find(|(n, _)| n.contains("::f("))
            .unwrap_or_else(|| panic!("{:?}", units.keys()));
        assert!(u.causes.is_empty(), "{conv}: {u:?}");
        u.digest
    };
    assert_eq!(d("C *"), d("C<T> *"));
    assert_ne!(d("C *"), d("C<T *> *"));
    assert_ne!(d("C *"), d("const C *"));
}

/// An expression argument of a CLASS template's specialisation in the
/// written target whose key leaves out its definition-time lookup set fails
/// closed, as the alias's argument does
/// (`wp329_conversion_id_with_an_incomplete_argument_fails_closed`).
#[test]
fn zz_r305_class_template_expression_argument_fails_closed() {
    let source = "template<int> struct B {};\n\
        int f(int);\n\
        template<class T> void observe(T t) { (void)t.operator B<f(T{})>*(); }\n";
    let units = units(source);
    let (_, u) = units.iter().find(|(n, _)| n.contains("observe(")).unwrap();
    assert!(u.causes.contains(&Cause::Unaccounted("spelling/conversion-name")), "{u:?}");
}

/// The alias template itself is part of the operand: two alias templates
/// with the same written arguments and the same result (`void`) substitute
/// differently (`first_void<X>` also needs `X::other`).
#[test]
fn zz_r305_which_alias_template_is_kept() {
    let d = |conv: &str| {
        let source = format!(
            "{ZZ_PRELUDE}template<class U> using first_void = n::void_t<typename U::other>;\n\
             template<class...> using void2 = void;\n\
             template<class T> void observe(T t) {{ (void)t.operator {conv}(); }}\n"
        );
        let units = units(&source);
        let (_, u) = units.iter().find(|(n, _)| n.contains("observe(")).unwrap();
        assert!(u.causes.is_empty(), "{conv}: {u:?}");
        u.digest
    };
    let base = d("n::void_t<typename T::conv> *");
    assert_ne!(d("first_void<typename T::conv> *"), base);
    assert_ne!(d("void2<typename T::conv> *"), base);
}

/// An alias met in a qualifier's prefix (an identifier's, a type's) is
/// kept.
#[test]
fn zz_r305_alias_in_a_qualifier_prefix_is_kept() {
    let prelude = "template<class> struct Q { struct X { typedef int type; template<class> struct R { typedef int type; }; }; \
         template<class> struct R { typedef int type; }; };\n";
    for conv in [
        "typename Q<n::void_t<typename T::conv>>::X::type *",
        "typename Q<n::void_t<typename T::conv>>::template R<T>::type *",
        "typename Q<n::void_t<typename T::conv>>::X::template R<T>::type *",
    ] {
        let d = |c: &str| {
            let source = format!(
                "{ZZ_PRELUDE}{prelude}template<class T> void observe(T t) {{ (void)t.operator {c}(); }}\n"
            );
            let units = units(&source);
            let (_, u) = units.iter().find(|(n, _)| n.contains("observe(")).unwrap();
            assert!(u.causes.is_empty(), "{c}: {u:?}");
            u.digest
        };
        assert_ne!(d(conv), d(&conv.replace("T::conv", "T::missing")), "{conv}");
    }
}

/// Levels Kiln gives only as a written form the walk cannot key (decltype,
/// a function type, an array) fail closed.
#[test]
fn zz_r305_unkeyed_levels_fail_closed() {
    let u = zz_observe("decltype(T::f()) *");
    assert!(u.causes.contains(&Cause::Unaccounted("spelling/conversion-name")), "{u:?}");
    let source = "template<class T> struct H {\n\
          typedef void (*F)(typename T::conv);\n\
          void f(T t) { (void)t.operator F(); }\n\
        };\n";
    let units = units(source);
    let (_, u) = units.iter().find(|(n, _)| n.ends_with("::f(type-parameter-0-0)")).unwrap();
    assert!(u.causes.contains(&Cause::Unaccounted("spelling/conversion-name")), "{u:?}");
}

/// Non-dependent: a declaration of a conversion to a same-spelled type in
/// another namespace differs.
#[test]
fn zz_r305_non_dependent_other_namespace_differs() {
    let d = |t: &str| {
        let source = format!(
            "namespace a {{ template<class> struct A {{}}; }} namespace b {{ template<class> struct A {{}}; }}\n\
             struct H {{ operator a::A<int>() const; operator b::A<int>() const; }};\n\
             int use(const H &h) {{ (void)h.operator {t}(); return 0; }}\n"
        );
        let units = units(&source);
        let (_, u) = units.iter().find(|(n, _)| n.contains("use(")).unwrap_or_else(|| panic!("{:?}", units.keys()));
        assert!(u.causes.is_empty(), "{t}: {u:?}");
        u.digest
    };
    assert_ne!(d("a::A<int>"), d("b::A<int>"));
}
