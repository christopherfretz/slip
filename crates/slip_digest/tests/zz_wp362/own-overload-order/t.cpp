// std: c++20
#include "side.h"
// Review probe (WP-362, Kiln WP-4869). The owner of `fn` in `w` is `U` on
// both sides and the found set has two declarations on both sides, but the
// second one is a different overload: `U::fn(int)` before `w` on side A,
// `U::fn(long)` before `w` on side B (the other one after). clang 19:
// `U<BaseM>::w` is 8 on side A and 9 on side B.
struct BaseM { static constexpr int fn(BaseM) { return 7; } };
template <class M> struct U : M {
  using M::fn;
#ifndef B
  static constexpr int fn(int) { return 8; }
#else
  static constexpr int fn(long) { return 9; }
#endif
  static constexpr int w = fn(0);
#ifndef B
  static constexpr int fn(long) { return 9; }
#else
  static constexpr int fn(int) { return 8; }
#endif
};
constexpr int x = U<BaseM>::w;
