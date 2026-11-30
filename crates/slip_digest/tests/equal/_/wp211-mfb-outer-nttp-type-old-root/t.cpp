// std: c++20
#include "side.h"
// WP-211 (MF-B variant): old-root migration (N::Y -> ::N::Y) with outer-param NTTP type, instantiated.
namespace N {
template<int v> struct Y;
template<class V> struct S {
#ifdef B
  template<V v> friend struct ::N::Y;
#else
  template<V v> friend struct N::Y;
#endif
};
S<int> s;
}
