// std: c++20
#include "side.h"
// §9.5 TemplateTables `dependent_using_owner` (Kiln WP-4773): only the
// position of `Mid`'s `using M::fn;` moves, before `N` on side A and after
// it on side B. `N::v`'s initializer is not a complete-class context, so
// the unqualified `fn()` finds `Mid`'s dependent using-declaration on side
// A (owner `Mid`) and `O`'s on side B (owner `O`), and every instantiation
// binds differently (clang 19: `O<BaseFn>::Mid<MidFn>::N<OtherFn>::v` is 7
// on side A and 6 on side B). Member order is in no other row, so the
// owner, written as a reference to the class, is the one fact that
// differs. No instantiation: the pattern alone must differ.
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
