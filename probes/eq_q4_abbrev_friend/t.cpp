// std: c++20
#include "side.h"

namespace N {
template<class T> int peek(const T&);
template<class V> struct S {
#ifdef B
  friend int N::peek(const auto&);
#else
  friend int peek(const auto&);
#endif
};
}
