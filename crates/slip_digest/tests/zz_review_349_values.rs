//! Review probes for WP-349 (Kiln 658a1fc04): Kiln's constant values for
//! enclosing-class dependent using-declarations against clang 19. Each
//! source holds a `static_assert` with clang 19's value; Kiln must parse
//! it without errors.

fn errors(src: &str, defines: &[&str]) -> (u32, String) {
    let files = [("main.cpp", src)];
    let snippet =
        slip_kiln::snippet::Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    let extra = slip_kiln::snippet::Extra { defines, ..Default::default() };
    slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| (p.errors, p.diagnostics.clone()))
        .unwrap()
}

fn check(name: &str, src: &str, defines: &[&str]) -> bool {
    let (n, d) = errors(src, defines);
    eprintln!("{name} {defines:?}: {n} errors{}", if n > 0 { format!("\n{d}") } else { String::new() });
    n == 0
}

const MEMBER_ORDER: &str = "struct BaseFn { static constexpr int fn() { return 6; } };
struct MidFn { static constexpr int fn() { return 7; } };
struct OtherFn { static constexpr int fn() { return 9; } };
template <class T> struct O : T {
  using T::fn;
  template <class M> struct Mid : M {
#ifndef B
    using M::fn;
#endif
    template <class X> struct N : X {
      static constexpr int v = fn();
    };
#ifdef B
    using M::fn;
#endif
  };
};
static_assert(O<BaseFn>::Mid<MidFn>::N<OtherFn>::v == EXP);
";

const TYPE_BODY: &str = "struct Base { struct In { static constexpr int k = 6; }; };
struct OtherE { struct In { static constexpr int k = 9; }; };
template<class T> struct O : T {
  using typename T::In;
  template<class X> struct N : X {
    static constexpr int f() { return In::k; }
  };
};
static_assert(O<Base>::N<OtherE>::f() == 6);
";

const TYPE_DEFAULT: &str = "struct Base { struct In { static constexpr int k = 6; }; };
struct OtherE { struct In { static constexpr int k = 9; }; };
template<class T> struct O : T {
  using typename T::In;
  template<class X> struct N : X {
    template<class U, int M = In::k> struct I { static constexpr int v = M; };
  };
};
static_assert(O<Base>::N<OtherE>::I<int>::v == 6);
";

const TYPE_SIZEOF: &str = "struct Base { struct In { char a[6]; }; };
struct OtherE { struct In { char a[9]; }; };
template<class T> struct O : T {
  using typename T::In;
  template<class X> struct N : X {
    static constexpr int f() { return sizeof(In); }
  };
};
static_assert(O<Base>::N<OtherE>::f() == 6);
";

const TYPE_ALIAS: &str = "struct Base { struct In { static constexpr int k = 6; }; };
struct OtherE { struct In { static constexpr int k = 9; }; };
template<class T> struct O : T {
  using typename T::In;
  template<class X> struct N : X {
    using J = In;
  };
};
static_assert(O<Base>::N<OtherE>::J::k == 6);
";

const VALUE_THREE_LEVELS: &str = "struct BaseFn { static constexpr int fn() { return 6; } };
struct MidFn { static constexpr int fn() { return 7; } };
struct OtherFn { static constexpr int fn() { return 9; } };
template <class T> struct O : T {
  using T::fn;
  template <class M> struct Mid : M {
    template <class X> struct N : X {
      static constexpr int f() { return fn(); }
    };
  };
};
static_assert(O<BaseFn>::Mid<MidFn>::N<OtherFn>::f() == 6);
";

const VALUE_DATA: &str = "struct Base { static constexpr int k = 6; };
struct OtherE { static constexpr int k = 9; };
template<class T> struct O : T {
  using T::k;
  template<class X> struct N : X {
    static constexpr int f() { return k; }
  };
};
static_assert(O<Base>::N<OtherE>::f() == 6);
";

#[test]
fn zz_review_349_member_order_owner_value() {
    let a = check("member-order A", MEMBER_ORDER, &["EXP=7"]);
    let b = check("member-order B", MEMBER_ORDER, &["B=1", "EXP=6"]);
    assert!(a && b, "Kiln disagrees with clang 19 (A 7, B 6)");
}

#[test]
fn zz_review_349_type_form_values() {
    let mut ok = true;
    for (n, s) in [
        ("type-body", TYPE_BODY),
        ("type-default", TYPE_DEFAULT),
        ("type-sizeof", TYPE_SIZEOF),
        ("type-alias", TYPE_ALIAS),
    ] {
        ok &= check(n, s, &[]);
    }
    assert!(ok);
}

#[test]
fn zz_review_349_value_form_values() {
    let mut ok = true;
    for (n, s) in [("value-three-levels", VALUE_THREE_LEVELS), ("value-data", VALUE_DATA)] {
        ok &= check(n, s, &[]);
    }
    assert!(ok);
}

/// Negative control: the swapped expectations fail, so the defines reach
/// the source and Kiln evaluates the assertion.
#[test]
fn zz_review_349_member_order_owner_value_negative() {
    assert!(!check("member-order A wrong", MEMBER_ORDER, &["EXP=6"]));
    assert!(!check("member-order B wrong", MEMBER_ORDER, &["B=1", "EXP=7"]));
}
