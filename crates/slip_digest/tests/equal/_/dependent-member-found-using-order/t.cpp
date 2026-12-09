// std: c++20
#include "side.h"
// WP-363, from the WP-362 review (Kiln WP-4869): the same found set in
// another order. `Mid`'s two non-dependent using-declarations swap places,
// both before `N`, so `fn` in `N::v` finds {using M::fn, PFn::fn, ZFn::fn}
// on both sides, in another declaration order (clang 19: 8 on both). The
// set is written sorted, so `N::v` and `Mid` are equal; written in found
// order, `Mid::N::v` would differ.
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
