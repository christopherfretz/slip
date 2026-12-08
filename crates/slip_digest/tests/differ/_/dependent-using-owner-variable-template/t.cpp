// std: c++20
#include "side.h"
// digest-kinds TemplateTables `dependent_using_owner`: the name is in the
// initializer of a static data member template of `N` (owner `Mid` on
// side A, `O` on side B; clang 19: `O<BaseFn>::Mid<MidFn>::N<OtherFn>::v<char>`
// is 7 against 6). Pattern only.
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
      template <class U> static constexpr int v = fn() + sizeof(U) - 1;
    };
#ifdef B
    using M::fn;
#endif
  };
};
