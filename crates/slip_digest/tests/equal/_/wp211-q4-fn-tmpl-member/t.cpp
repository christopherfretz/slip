// std: c++20
#include "side.h"
// WP-211 (Q4 variant): member friend function template requalified in class template.
namespace N {
struct O {
  template<class T> int peek(const T &);
};
template<class V> struct S {
#ifdef B
  template<class T> friend int ::N::O::peek(const T &);
#else
  template<class T> friend int O::peek(const T &);
#endif
};
S<int> s;
}
