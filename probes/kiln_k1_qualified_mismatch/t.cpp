// std: c++20
#include "side.h"

namespace N {
template<int v> struct Y;
template<class V> struct S {
  template<V v> friend struct N::Y;
};
S<long> s;
}
