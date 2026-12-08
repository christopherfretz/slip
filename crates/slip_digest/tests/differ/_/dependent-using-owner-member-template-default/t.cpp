// std: c++20
#include "side.h"
// digest-kinds TemplateTables `dependent_using_owner`: the name is in a
// default template argument of a member template of `N`, which is no
// complete-class context, so the owner follows the order (`Mid` on side
// A, `O` on side B; clang 19: `O<BaseFn>::Mid<MidFn>::N<OtherFn>::I<int>::v`
// is 7 against 6). Pattern only.
struct BaseFn { static constexpr int fn() { return 6; } };
struct MidFn { static constexpr int fn() { return 7; } };
struct OtherFn { static constexpr int fn() { return 9; } };
template <class T> struct O : T {
  using T::fn;
  template <class M> struct Mid : M {
#ifndef B
    using M::fn;
#endif
    template <class X> struct N : X {
      template <class U, int K = fn()> struct I { static constexpr int v = K; };
    };
#ifdef B
    using M::fn;
#endif
  };
};
