// std: c++20
#include "side.h"
// WP-353 known limit. The owner of `fn` is `Mid` on both sides, but
// `Mid`'s second using-declaration `using P::fn;` is declared before `N` on
// side A and after it on side B. `N::v`'s initializer is no complete-class
// context, so the set found at the definition binds it: {M::fn, P::fn} on
// side A and {M::fn} on side B (clang 19: 8 against 7). Kiln records that
// set and instantiates from it (WP-4869), but the digest does not read it
// (`dependent_member_found` is out), so the digests are equal: a wrong
// `equal`. Pattern only. When the row is in, this pair differs: move it to
// `differ/_/` with the lines its `expect.txt` names.
struct BaseFn { static constexpr int fn(long) { return 6; } };
struct MidFn { static constexpr int fn(long) { return 7; } };
struct PFn { static constexpr int fn(int) { return 8; } };
struct OtherFn { };
template <class T> struct O : T {
  using T::fn;
  template <class M, class P> struct Mid : M, P {
    using M::fn;
#ifndef B
    using P::fn;
#endif
    template <class X> struct N : X {
      static constexpr int v = fn(0);
    };
#ifdef B
    using P::fn;
#endif
  };
};
