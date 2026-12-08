// std: c++20
#include "side.h"
// digest-kinds TemplateTables `dependent_using_owner`: the name is in a
// `decltype` in a member function's return type, which is no complete-class
// context, so the owner follows the order (`Mid` on side A, `O` on side B)
// and so does the type of every instantiation (clang 19:
// `O<BaseFn>::Mid<MidFn>::N<OtherFn>::g()` is a `long` against an `int`).
// The type is canonical by its profile, which holds no owner: the owner is
// a fact of the unit's own spelling. Pattern only.
struct BaseFn { static constexpr int fn() { return 6; } };
struct MidFn { static constexpr long fn() { return 7; } };
struct OtherFn { static constexpr char fn() { return 9; } };
template <class T> struct O : T {
  using T::fn;
  template <class M> struct Mid : M {
#ifndef B
    using M::fn;
#endif
    template <class X> struct N : X {
      static auto g() -> decltype(fn());
    };
#ifdef B
    using M::fn;
#endif
  };
};
