// std: c++20
#include "side.h"
// WP-211 FR1 (WA-2 bug class): S in N, ::peek at global scope.
template<class T> constexpr int peek(const T &);
namespace N {
template<class V> class S {
  static constexpr int secret = 7;
#ifdef B
  template<class T> friend constexpr int ::peek(const T &);
#else
  template<class T> friend constexpr int peek(const T &);
#endif
};
}
#ifdef CHECK
template<class T> constexpr int peek(const T &) {
  if constexpr (requires { ::N::S<T>::secret; }) return 1; else return 0;
}
#ifdef B
static_assert(::peek(0) == 1);
#else
static_assert(::peek(0) == 0);
#endif
#endif
