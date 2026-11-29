// std: c++20
#include "side.h"

namespace N {
template<int> struct Y;
template<class V> struct S {
  struct M {
#ifdef B
    template<V v> friend struct N::Y;
#else
    template<V v> friend struct Y;
#endif
  };
};
S<int>::M m;
}
