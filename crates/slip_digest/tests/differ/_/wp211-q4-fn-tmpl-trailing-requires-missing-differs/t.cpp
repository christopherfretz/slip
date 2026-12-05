// std: c++20
#include "side.h"
// WP-211 FR1 (fail-closed pin, SF1 / R4): N::peek has trailing requires, friend omits it;
// clang++-19 gives both sides one meaning inside the class template (declaring an
// undeclared friend N::peek), while Slip fails closed so the pair differs.
namespace N {
template<class T> int peek(const T &) requires (sizeof(T) > 0);
template<class V> class S {
#ifdef B
  template<class T> friend int N::peek(const T &);
#else
  template<class T> friend int peek(const T &);
#endif
};
}
