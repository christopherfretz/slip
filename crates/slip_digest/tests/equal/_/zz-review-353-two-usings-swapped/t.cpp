// std: c++20
#include "side.h"
// Review probe (WP-353): `Mid`'s two using-declarations swap places, both
// before `N` on both sides: same owner, same set found, same binding (clang
// 19: 8 on both). Equal.
struct BaseFn { static constexpr int fn(long) { return 6; } };
struct MidFn { static constexpr int fn(long) { return 7; } };
struct PFn { static constexpr int fn(int) { return 8; } };
struct OtherFn { };
template <class T> struct O : T {
  using T::fn;
  template <class M, class P> struct Mid : M, P {
#ifndef B
    using M::fn;
    using P::fn;
#else
    using P::fn;
    using M::fn;
#endif
    template <class X> struct N : X {
      static constexpr int v = fn(0);
    };
  };
};
constexpr int w = O<BaseFn>::Mid<MidFn, PFn>::N<OtherFn>::v;
