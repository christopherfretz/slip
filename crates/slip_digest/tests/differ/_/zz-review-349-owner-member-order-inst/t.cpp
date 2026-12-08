// std: c++20
#include "side.h"
// Review probe (WP-349): as `equal/_/zz-review-349-owner-member-order`, with
// the instantiation (clang 19: 7 on side A, 6 on side B).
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
      static constexpr int v = fn();
    };
#ifdef B
    using M::fn;
#endif
  };
};
constexpr int w = O<BaseFn>::Mid<MidFn>::N<OtherFn>::v;
