// std: c++20
#include "side.h"

namespace N {
template<class T> int peek(const T&);
inline namespace I {
template<class V> class S {
#ifdef B
  template<class T> friend int N::peek(const T&);
#else
  template<class T> friend int peek(const T&);
#endif
};
S<int> s;
}
}
