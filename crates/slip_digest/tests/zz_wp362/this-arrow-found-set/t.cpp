// std: c++20
#include "side.h"
// Review probe (WP-362, Kiln WP-4869): an explicit `this->fn` that finds a
// dependent using-declaration has a found set and no owner. The set is
// {using M::fn, PFn::fn} on side A and {using M::fn, QFn::fn} on side B, so
// `h` must differ: clang 19 gives 8 against 9 for Mid<Base>().h().
struct Base { static constexpr int fn(Base) { return 7; } };
struct PFn { static constexpr int fn(int) { return 8; } };
struct QFn { static constexpr int fn(int) { return 9; } };
template <class M> struct Mid : M, PFn, QFn {
  using M::fn;
#ifndef B
  using PFn::fn;
#else
  using QFn::fn;
#endif
  constexpr int h() const { return this->fn(0); }
};
