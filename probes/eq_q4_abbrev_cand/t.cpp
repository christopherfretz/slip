// std: c++20
#include "side.h"

namespace N {
int peek(const auto&);
template<class V> struct S {
#ifdef B
  template<class T> friend int N::peek(const T&);
#else
  template<class T> friend int peek(const T&);
#endif
};
}
