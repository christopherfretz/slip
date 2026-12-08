// std: c++20
#include "side.h"
// Review probe (WP-349, digest-kinds TemplateTables `dependent_using_owner`,
// out). Only the position of `Mid`'s `using M::fn;` moves: before `N` on
// side A, after it on side B. `N::v`'s initializer is not a complete-class
// context, so the unqualified `fn()` finds `Mid`'s dependent using on side A
// (owner `Mid`) and `O`'s on side B (owner `O`). Every instantiation binds
// differently (clang 19: O<BaseFn>::Mid<MidFn>::N<OtherFn>::v is 7 on side
// A, 6 on side B). No instantiation here. The pattern's definition-context
// binding differs, as in `zz-review-349-unresolved-found-order`, whose `g`
// differs; this pair must differ in `N::v` too. It fails at WP-349's head:
// both sides digest equal.
struct BaseFn { static constexpr int fn() { return 6; } };
struct MidFn { static constexpr int fn() { return 7; } };
struct OtherFn { static constexpr int fn() { return 9; } };
template <class T> struct O : T {
  using T::fn;
  template <class M> struct Mid : M {
#ifndef B
    using M::fn;
#endif
    template <class X> struct N : X {
      static constexpr int v = fn();
    };
#ifdef B
    using M::fn;
#endif
  };
};
