// std: c++20
#include "side.h"
// WP-211 (MF-B variant): outer-param NTTP type through a macro, instantiated.
#define FR(q) template<V v> friend struct q Y;
namespace N {
template<int v> struct Y;
template<class V> struct S {
#ifdef B
  FR(N::)
#else
  FR()
#endif
};
S<int> s;
}
