// std: c++20
#include "side.h"

namespace N {
template<class T> constexpr int peek(const T&);
inline namespace I {
template<class V> class S {
  static constexpr int secret = 7;
#ifdef B
  template<class T> friend constexpr int N::peek(const T&);
#else
  template<class T> friend constexpr int peek(const T&);
#endif
};
}
template<class T> constexpr int peek(const T&) { if constexpr (requires { S<T>::secret; }) return 1; else return 0; }
}
constexpr int has = N::peek(1);
#ifdef CHECK
#ifdef B
static_assert(has == 1);
#else
static_assert(has == 0);
#endif
#endif
