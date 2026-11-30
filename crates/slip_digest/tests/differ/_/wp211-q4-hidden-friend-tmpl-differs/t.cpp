// std: c++20
#include "side.h"
// WP-211 FR1 (fail-closed pin, SF3 / R6): N has unrelated visible peek(T, T) plus
// ADL_ONLY hidden friend peek(const T&) declared in class template Other (instantiated);
// clang++-19 gives both sides one meaning (redeclaring Other's hidden friend), while
// Slip intentionally fails closed so the pair differs.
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
