// std: c++20
#include "side.h"
// WP-211 (fail-closed pin, Q4 signature mismatch): N::peek takes `const T &`, friend
// takes `T *`; clang++-19 gives both sides one meaning inside the class template
// (declaring an undeclared friend N::peek(T *)), while Slip fails closed so the pair differs.
namespace N {
template<class T> int peek(const T &);
template<class V> struct S {
#ifdef B
  template<class T> friend int N::peek(T *);
#else
  template<class T> friend int peek(T *);
#endif
};
}
