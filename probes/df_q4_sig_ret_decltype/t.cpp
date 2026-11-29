// std: c++20
#include "side.h"
template<class T> concept C = sizeof(T) > 0;
namespace N {
template<class T> auto peek(const T& t) -> decltype(t);
template<class V> struct S {
#ifdef B
  template<class T> friend auto N::peek(const T& t) -> const T&;
#else
  template<class T> friend auto peek(const T& t) -> const T&;
#endif
};
}
