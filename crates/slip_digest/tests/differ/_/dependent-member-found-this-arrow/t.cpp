// std: c++20
#include "side.h"
// WP-363, from the WP-362 review (Kiln WP-4869): an explicit `this->fn`
// that finds a dependent using-declaration has a found set
// (`dependent_member_found`) and no owner (`dependent_using_owner`), so the
// set is its only `expr_maps` entry. The set is {using M::fn, PFn::fn} on
// side A and {using M::fn, QFn::fn} on side B, so `h` differs: clang 19
// gives 8 against 9 for Mid<Base>().h(). Without the walk's mark of the
// found-set table, `h` would be equal.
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
