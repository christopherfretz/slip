// std: c++20
#include "side.h"
// WP-211 FR1 (SF1 / R4): N::peek has no requires, friend adds trailing requires.
namespace N {
template<class T> int peek(const T &);
template<class V> class S {
#ifdef B
  template<class T> friend int N::peek(const T &) requires (sizeof(T) > 0);
#else
  template<class T> friend int peek(const T &) requires (sizeof(T) > 0);
#endif
};
}
