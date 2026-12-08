// std: c++20
#include "side.h"
// digest-kinds TemplateTables `dependent_using_owner` (out, Kiln WP-4773): the
// unqualified `fn()` in `N::f` finds an enclosing class's dependent
// using-declaration, `O`'s on side A and `Mid`'s on side B, so the owner
// differs and so does the call's binding (clang 19: 6 against 7). The pattern
// `N::f` is the same name on both sides and is equal; the difference is in
// the using-declaration units that moved and in the instantiation's
// definition, which binds `BaseFn::fn` or `MidFn::fn`.
struct BaseFn { static constexpr int fn() { return 6; } };
struct MidFn { static constexpr int fn() { return 7; } };
struct OtherFn { static constexpr int fn() { return 9; } };
template <class T> struct O : T {
#ifndef B
  using T::fn;
#endif
  template <class M> struct Mid : M {
#ifdef B
    using M::fn;
#endif
    template <class X> struct N : X {
      static constexpr int f() { return fn(); }
    };
  };
};
constexpr int v = O<BaseFn>::Mid<MidFn>::N<OtherFn>::f();
