// std: c++20
#include "side.h"
// digest-kinds TemplateTables `dependent_using_owner`: `Mid`'s
// `using M::fn;` moves from before `N` to after it, as in
// `differ/TemplateTables/dependent_using_owner`, but the name is in
// a default argument, a complete-class context of `N` and so of `Mid`
// ([class.mem]): lookup sees the whole of `Mid` and finds its using on
// both sides (clang 19: 7 on both). Same owner, same binding, another
// member order: equal.
struct BaseFn { static constexpr int fn() { return 6; } };
struct MidFn { static constexpr int fn() { return 7; } };
struct OtherFn { static constexpr int fn() { return 9; } };
template <class T> struct O : T {
  using T::fn;
  template <class M> struct Mid : M {
#ifndef B
    using M::fn;
#endif
    template <class X> struct N : X { static constexpr int f(int a = fn()) { return a; } };
#ifdef B
    using M::fn;
#endif
  };
};
