// std: c++20
#include "side.h"
// digest-kinds TemplateTables `dependent_using_owner`: as
// `differ/TemplateTables/dependent_using_owner`, with `N` a plain nested
// class of `Mid` (no member template, no dependent base of its own). The
// owner is `Mid` on side A and `O` on side B (clang 19:
// `O<BaseFn>::Mid<MidFn>::N::v` is 7 against 6). Pattern only.
struct BaseFn { static constexpr int fn() { return 6; } };
struct MidFn { static constexpr int fn() { return 7; } };
struct OtherFn { static constexpr int fn() { return 9; } };
template <class T> struct O : T {
  using T::fn;
  template <class M> struct Mid : M {
#ifndef B
    using M::fn;
#endif
    struct N { static constexpr int v = fn(); };
#ifdef B
    using M::fn;
#endif
  };
};
