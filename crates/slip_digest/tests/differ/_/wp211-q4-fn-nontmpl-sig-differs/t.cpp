// std: c++20
#include "side.h"
// WP-211 (Q4 meaning change): N declares `int g(int);`; side A befriends existing N::g(int)
// while side B declares a distinct hidden friend `g(long)`.
namespace N {
int g(int);
template<class V> struct S {
#ifdef B
  friend int g(long);
#else
  friend int g(int);
#endif
};
}
