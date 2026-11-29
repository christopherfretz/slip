// std: c++20
#include "side.h"
template<class T> concept C = sizeof(T) > 0;
namespace N {
template<class T, class U> int peek(const T&, const U&);
template<class V> struct S {
#ifdef B
  template<class U, class T> friend int N::peek(const T&, const U&);
#else
  template<class U, class T> friend int peek(const T&, const U&);
#endif
};
}
