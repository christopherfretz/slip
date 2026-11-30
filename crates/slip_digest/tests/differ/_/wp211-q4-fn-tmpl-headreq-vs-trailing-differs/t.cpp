// std: c++20
#include "side.h"
// WP-211 FR1 (SF1 / R4): N::peek has head requires, friend has trailing requires.
namespace N {
template<class T> requires (sizeof(T) > 0) int peek(const T &);
template<class V> class S {
#ifdef B
  template<class T> friend int N::peek(const T &) requires (sizeof(T) > 0);
#else
  template<class T> friend int peek(const T &) requires (sizeof(T) > 0);
#endif
};
}
