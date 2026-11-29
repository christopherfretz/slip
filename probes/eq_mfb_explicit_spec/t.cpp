// std: c++20
#include "side.h"

namespace N {
template<int> struct Y;
template<class V> struct S {};
template<> struct S<int> {
#ifdef B
  template<int v> friend struct N::Y;
#else
  template<int v> friend struct Y;
#endif
};
S<int> s;
}
