// std: c++20
#include "side.h"
// WP-362 control (Kiln WP-4869). `fn` in `N::v`, an implicit dependent
// member reference, finds at the definition the same two declarations on
// both sides: `using M::fn;` and `MidFn::fn`. Side A reaches `MidFn::fn`
// through `using MidFn::fn;`, side B through `using QFn::fn;`, where
// `QFn` derives from `MidFn`: two using-declarations, two shadows, one
// target ([namespace.udecl]/1). `Mid` differs, in its using-declarations,
// which are two members. The using-declaration's spelling is not in the
// key (both shadows are members of `Mid`, with one target), so `N::v` and
// `w` do not differ: clang 19 gives 7 on both sides, and every
// instantiation of `N::v` calls the same `fn`.
struct BaseFn { static constexpr int fn(long) { return 6; } };
struct MidFn { static constexpr int fn(int) { return 7; } };
struct QFn : MidFn { };
struct OtherFn { };
template <class M> struct Mid : M, QFn {
  using M::fn;
#ifndef B
  using MidFn::fn;
#else
  using QFn::fn;
#endif
  template <class X> struct N : X {
    static constexpr int v = fn(0);
  };
};
constexpr int w = Mid<BaseFn>::N<OtherFn>::v;
