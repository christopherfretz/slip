#include "side.h"
// std: c++20
// WP-218 review (probe landed in fix round 1) (Q3, retired row 33, Kiln friend_head_refs): two friend class templates whose heads are the same text (the row-33 span-ambiguity shape); side B rebinds ok in both heads.
namespace lib { struct A {}; constexpr bool ok(A, long) { return true; }
#ifdef B
constexpr bool ok(A, int) { return true; }
#endif
}
namespace N {
template <class T> requires (ok(lib::A{}, 1)) struct X;
template <class T> requires (ok(lib::A{}, 1)) struct Y;
}
struct S {
  template <class T> requires (ok(lib::A{}, 1)) friend struct N::X;
  template <class T> requires (ok(lib::A{}, 1)) friend struct N::Y;
};
