// std: c++20
#include "side.h"
// WP-211 FR1 (MF2 positive): class template at global scope befriending global ::peek.
template<class T> constexpr int peek(const T &);
template<class V> class S {
  static constexpr int secret = 7;
#ifdef B
  template<class T> friend constexpr int ::peek(const T &);
#else
  template<class T> friend constexpr int peek(const T &);
#endif
};
#ifdef CHECK
template<class T> constexpr int peek(const T &) {
  if constexpr (requires { ::S<T>::secret; }) return 1; else return 0;
}
static_assert(::peek(0) == 1);
#endif
