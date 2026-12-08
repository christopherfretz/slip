// std: c++20
#include "side.h"
// §9.5 TemplateTables `dependent_member_found` (Kiln WP-4869): only the
// position of `U`'s own `fn(int)` moves, before `w` on side A and after it
// on side B. `w`'s initializer is not a complete-class context, so the
// unqualified `fn(0)`, an implicit dependent member reference (`U` has a
// dependent base), binds the set found at the definition: {using M::fn,
// U::fn(int)} on side A and {using M::fn} on side B (clang 19:
// `U<BaseM>::w` is 8 on side A and 7 on side B). The owner is `U` on both
// sides; the found set is the fact that differs. No instantiation: the
// pattern alone must differ.
struct BaseM { static constexpr int fn(double) { return 7; } };
template <class M> struct U : M {
  using M::fn;
#ifndef B
  static constexpr int fn(int) { return 8; }
#endif
  static constexpr int w = fn(0);
#ifdef B
  static constexpr int fn(int) { return 8; }
#endif
};
