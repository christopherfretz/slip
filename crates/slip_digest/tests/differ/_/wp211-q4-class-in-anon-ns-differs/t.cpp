// std: c++20
#include "side.h"
// WP-211 FR1 (WA-2 bug class): S in anonymous namespace inside N, peek directly in N.
namespace N {
template<class T> constexpr int peek(const T &);
namespace {
template<class V> class S {
  static constexpr int secret = 7;
#ifdef B
  template<class T> friend constexpr int N::peek(const T &);
#else
  template<class T> friend constexpr int peek(const T &);
#endif
};
}
}
#ifdef CHECK
namespace N {
template<class T> constexpr int peek(const T &) {
  if constexpr (requires { S<T>::secret; }) return 1; else return 0;
}
}
#ifdef B
static_assert(N::peek(0) == 1);
#else
static_assert(N::peek(0) == 0);
#endif
#endif
