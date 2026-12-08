// std: c++20
#include "side.h"
// Review probe (WP-362, Kiln WP-4869): the same found set in another order.
// `Mid`'s two non-dependent using-declarations swap places, both before
// `N`; `fn` in `N::v` finds {using M::fn, PFn::fn, ZFn::fn} on both sides
// (clang 19: 8 on both). `N::v` must not differ: the set is sorted.
struct BaseFn { static constexpr int fn(BaseFn) { return 6; } };
struct PFn { static constexpr int fn(int) { return 8; } };
struct ZFn { static constexpr int fn(long) { return 9; } };
struct OtherFn { };
template <class M> struct Mid : M, PFn, ZFn {
  using M::fn;
#ifndef B
  using PFn::fn;
  using ZFn::fn;
#else
  using ZFn::fn;
  using PFn::fn;
#endif
  template <class X> struct N : X {
    static constexpr int v = fn(0);
  };
};
constexpr int w = Mid<BaseFn>::N<OtherFn>::v;
