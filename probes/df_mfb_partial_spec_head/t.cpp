// std: c++20
#include "side.h"

namespace N {
template<int> struct Y;
template<class V> struct S;
template<class V> struct S<V*> {
#ifdef B
  template<int v> friend struct Y;
#else
  template<V v> friend struct Y;
#endif
};
S<int*> s;
}
