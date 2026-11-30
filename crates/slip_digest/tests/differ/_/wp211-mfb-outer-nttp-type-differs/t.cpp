// std: c++20
#include "side.h"
// WP-211 (MF-B meaning change): template<V v> vs template<int v> with S<int> instantiated.
namespace N {
template<int v> struct Y;
template<class V> struct S {
#ifdef B
  template<int v> friend struct N::Y;
#else
  template<V v> friend struct Y;
#endif
};
S<int> s;
}
