// std: c++20
#include "side.h"
// digest-kinds TemplateTables `dependent_member_found` (Kiln WP-4869;
// WP-353's known limit until WP-362). The owner of `fn` is `Mid` on both
// sides, but `Mid`'s own `fn(int)` is declared before `N` on side A and
// after it on side B. `N::v`'s initializer is no complete-class context, so
// the set found at the definition binds it: {using M::fn, Mid::fn(int)} on
// side A and {using M::fn} on side B (clang 19: 8 against 7). Kiln records
// that set and instantiates from it. With the instantiation.
struct BaseFn { static constexpr int fn(long) { return 6; } };
struct MidFn { static constexpr int fn(long) { return 7; } };
struct OtherFn { };
template <class T> struct O : T {
  using T::fn;
  template <class M> struct Mid : M {
    using M::fn;
#ifndef B
    static constexpr int fn(int) { return 8; }
#endif
    template <class X> struct N : X {
      static constexpr int v = fn(0);
    };
#ifdef B
    static constexpr int fn(int) { return 8; }
#endif
  };
};
constexpr int w = O<BaseFn>::Mid<MidFn>::N<OtherFn>::v;
