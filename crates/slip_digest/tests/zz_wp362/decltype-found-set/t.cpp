// std: c++20
#include "side.h"
// Review probe (WP-362, Kiln WP-4869; the same-profile `decltype` shape
// Kiln's own exact_map_equiv leaves fail-open until Kiln WP-4920). The
// trailing return type of `g` is no complete-class context, so `fn(0)`
// binds the set found where it is written: {using M::fn, U::fn(int)} on
// side A and {using M::fn} on side B. Pattern only.
struct BaseM { static constexpr long fn(BaseM) { return 7; } };
template <class M> struct U : M {
  using M::fn;
#ifndef B
  static constexpr char fn(int) { return 8; }
#endif
  template <class X> static auto g(X) -> decltype(fn(0));
#ifdef B
  static constexpr char fn(int) { return 8; }
#endif
};
