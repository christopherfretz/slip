// std: c++20
#include "side.h"
template<class T> concept C = sizeof(T) > 0;
namespace N {
template<class T> requires C<T> int peek(const T&);
template<class V> struct S {
#ifdef B
  template<class T> friend int N::peek(const T&) requires C<T>;
#else
  template<class T> friend int peek(const T&) requires C<T>;
#endif
};
}
