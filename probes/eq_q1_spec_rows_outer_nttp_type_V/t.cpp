// std: c++20
#include "side.h"
namespace N {
template<int v> struct Y;
template<class V> struct S {
#ifdef B
  template<V v> friend struct N::Y;
#else
  template<V v> friend struct Y;
#endif
};
S<int> s;
}
