// std: c++20
#include "side.h"
// WP-362 control (Kiln WP-4869). `fn` in `N::v`, an implicit dependent
// member reference, finds at the definition the same two declarations on
// both sides: `using M::fn;` and `MidFn::fn`. Side A names `MidFn` in its
// using-declaration, side B the alias `MidAlias` of it: the same base
// class, so one using-declaration, spelt two ways ([namespace.udecl]/1).
// clang 19 gives 7 on both sides.
struct BaseFn { static constexpr int fn(long) { return 6; } };
struct MidFn { static constexpr int fn(int) { return 7; } };
using MidAlias = MidFn;
struct OtherFn { };
template <class M> struct Mid : M, MidFn {
  using M::fn;
#ifndef B
  using MidFn::fn;
#else
  using MidAlias::fn;
#endif
  template <class X> struct N : X {
    static constexpr int v = fn(0);
  };
};
constexpr int w = Mid<BaseFn>::N<OtherFn>::v;
