// std: c++20
#include "side.h"
// WP-433 review probe: a non-template friend function in a class template in
// inline `N::I`. Side A's unqualified friend declares a new `N::I::f`; side B
// befriends the earlier `N::f`.
namespace N {
int f(int);
inline namespace I {
template<class V> struct S {
#ifdef B
  friend int N::f(int);
#else
  friend int f(int);
#endif
};
}
}
