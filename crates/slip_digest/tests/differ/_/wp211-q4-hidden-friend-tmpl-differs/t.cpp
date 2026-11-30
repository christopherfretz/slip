// std: c++20
#include "side.h"
// WP-211 FR1 (SF3 / R6): N has unrelated visible peek(T, T) plus ADL_ONLY hidden friend
// peek(const T&) declared in class template Other (instantiated); must fail closed.
namespace N {
template<class T> int peek(T, T);
template<class U> struct Other {
  template<class T> friend int peek(const T &);
};
Other<int> o;
template<class V> class S {
#ifdef B
  template<class T> friend int N::peek(const T &);
#else
  template<class T> friend int peek(const T &);
#endif
};
}
