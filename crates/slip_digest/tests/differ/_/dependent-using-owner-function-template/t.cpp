// std: c++20
#include "side.h"
// digest-kinds TemplateTables `dependent_using_owner`: the class nest is
// local to a function template, so the owner is a local class (`Mid` on
// side A, `O` on side B; clang 19: `g<BaseFn, MidFn>()` is 7 against 6).
// Pattern only.
struct BaseFn { static constexpr int fn() { return 6; } };
struct MidFn { static constexpr int fn() { return 7; } };
struct OtherFn { static constexpr int fn() { return 9; } };
template <class T, class M> constexpr int g() {
  struct O : T {
    using T::fn;
    struct Mid : M {
#ifndef B
      using M::fn;
#endif
      struct N { enum { v = fn() }; };
#ifdef B
      using M::fn;
#endif
    };
  };
  return O::Mid::N::v;
}
