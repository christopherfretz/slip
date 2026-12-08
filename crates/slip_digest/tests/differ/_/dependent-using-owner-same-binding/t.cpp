// std: c++20
#include "side.h"
// digest-kinds TemplateTables `dependent_using_owner` (in, Kiln WP-4773): the
// owner differs (`O` on side A, `Mid` on side B) but both using-declarations
// name `BaseFn::fn` in the one instantiation, so it binds the same function
// (clang 19: 6 on both sides) and its definition is equal. The pattern
// `N::f` differs by its owner (WP-353): any `O<T>::Mid<M>` with `M` not `T`
// binds `T::fn` on side A and `M::fn` on side B, which this translation
// unit's one instantiation does not show.
struct BaseFn { static constexpr int fn() { return 6; } };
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
constexpr int v = O<BaseFn>::Mid<BaseFn>::N<OtherFn>::f();
