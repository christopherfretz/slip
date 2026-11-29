// std: c++20
#include "side.h"

namespace N {
inline namespace I { template<class T> int peek(const T&); }
template<class T> int peek(const T&);
template<class V> class S {
#ifdef B
  template<class T> friend int N::peek(const T&);
#else
  template<class T> friend int peek(const T&);
#endif
};
S<int> s;
}
