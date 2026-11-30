// std: c++20
#include "side.h"
// WP-211 (Q4 variant): friend function template in class template through a macro.
#define FR(q) template<class T> friend int q peek(const T &);
namespace N {
template<class T> int peek(const T &);
template<class V> struct S {
#ifdef B
  FR(N::)
#else
  FR()
#endif
};
S<int> s;
}
