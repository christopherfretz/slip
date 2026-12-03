#include "side.h"
// std: c++20
// WP-218 review (probe landed in fix round 1) (Q3, retired row 33, Kiln friend_head_refs): a friend class template of an inline namespace, named through the enclosing namespace; side B rebinds ok in its head.
namespace lib { struct A {}; constexpr bool ok(A, long) { return true; }
#ifdef B
constexpr bool ok(A, int) { return true; }
#endif
}
namespace N { inline namespace I {
template <class T> requires (ok(lib::A{}, 1)) struct X;
} }
struct S {
  template <class T> requires (ok(lib::A{}, 1)) friend struct N::X;
};
