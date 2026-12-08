// std: c++20
#include "side.h"
// Review probe (WP-353): `Mid`'s `using M::fn;` before `N` on side A,
// after it on side B; the unqualified `fn()` is in no complete-class
// context, so the owner is `Mid` on side A and `O` on side B (clang 19:
// 7 against 6). Pattern only.
struct BaseFn { static constexpr int fn() { return 6; } };
struct MidFn { static constexpr int fn() { return 7; } };
struct OtherFn { static constexpr int fn() { return 9; } };
template <int K> struct Box { static constexpr int k = K; };
template <class T> struct O : T {
  using T::fn;
  template <class M> struct Mid : M {
#ifndef B
    using M::fn;
#endif
    template <class X> struct N { static constexpr int h(Box<fn()> b = {}) { return b.k; } };
#ifdef B
    using M::fn;
#endif
  };
};
