// std: c++20
#include "side.h"
// WP-211 (MF-B variant): uninstantiated control for outer-param NTTP type.
namespace N {
template<int v> struct Y;
template<class V> struct S {
#ifdef B
  template<V v> friend struct N::Y;
#else
  template<V v> friend struct Y;
#endif
};
}
