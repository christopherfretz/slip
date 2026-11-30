// std: c++20
#include "side.h"
// WP-211 (Q4 meaning change): non-template friend in N with inline namespace I;
// unqualified declares N::g while qualified N::g befriends N::I::g.
namespace N {
inline namespace I { int g(int); }
template<class V> struct S {
#ifdef B
  friend int N::g(int);
#else
  friend int g(int);
#endif
};
}
