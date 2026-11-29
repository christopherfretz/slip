// std: c++20
#include "side.h"
#define CHECK 1

namespace N {
inline namespace I { template<class T> constexpr int peek(const T&); }
template<class T> constexpr int peek(const T&);
template<class V> class S {
  static constexpr int secret = 7;
#ifdef B
  template<class T> friend constexpr int N::peek(const T&);
#else
  template<class T> friend constexpr int peek(const T&);
#endif
};
template<class T> constexpr int I::peek(const T&) { if constexpr (requires { S<T>::secret; }) return 1; else return 0; }
}
constexpr int i_has = N::I::peek(1);
#ifdef CHECK
#ifdef B
static_assert(i_has == 1);
#else
static_assert(i_has == 0);
#endif
#endif
