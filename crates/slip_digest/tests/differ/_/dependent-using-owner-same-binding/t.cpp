// std: c++20
#include "side.h"
// digest-kinds TemplateTables `dependent_using_owner` (out, Kiln WP-4773): the
// owner differs (`O` on side A, `Mid` on side B) but both using-declarations
// name `BaseFn::fn`, so the call binds the same function (clang 19: 6 on both
// sides). Only the using-declaration units that moved differ: the pattern
// `N::f` and the instantiation's definition are equal, as they must be for a
// fact that says how a name was reached.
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
