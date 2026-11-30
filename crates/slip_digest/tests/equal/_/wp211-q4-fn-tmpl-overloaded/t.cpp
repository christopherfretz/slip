// std: c++20
#include "side.h"
// WP-211 (Q4): overloaded namespace function templates, requalifying one in a class template.
namespace N {
template<class T> int peek(const T &);
template<class T> int peek(T *);
template<class V> struct S {
#ifdef B
  template<class T> friend int N::peek(const T &);
#else
  template<class T> friend int peek(const T &);
#endif
};
S<int> s;
}
