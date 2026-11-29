// std: c++20
#include "side.h"
template<class T> concept C = sizeof(T) > 0;
namespace N {
template<class T> int peek(const T&) noexcept(sizeof(T) > 1);
template<class V> struct S {
#ifdef B
  template<class T> friend int N::peek(const T&) noexcept(sizeof(T) > 2);
#else
  template<class T> friend int peek(const T&) noexcept(sizeof(T) > 2);
#endif
};
}
