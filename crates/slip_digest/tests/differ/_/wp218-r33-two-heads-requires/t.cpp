#include "side.h"
// std: c++20
// WP-218 review (probe landed in fix round 1) (Q3, retired row 33, Kiln friend_head_refs): two friend class templates of namespace scope; only Y's own template-head (its requires-clause) names f, which side B rebinds; the head's entry must be Y's friend unit's, not X's.
constexpr int f(int) { return 8; }
#ifdef B
constexpr int f(long) { return 9; }
#endif
namespace N {
template <class T> struct X;
template <class T> requires (f(1L) > 0) struct Y;
}
struct S {
  template <class T> friend struct N::X;
  template <class T> requires (f(1L) > 0) friend struct N::Y;
};
