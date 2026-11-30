// std: c++20
#include "side.h"
// WP-211 FR1 (WA-2 / MF2): S in inline namespace N::I with S<int> instantiated.
namespace N {
template<class T> constexpr int peek(const T &);
inline namespace I {
template<class V> class S {
  static constexpr int secret = 7;
#ifdef B
  template<class T> friend constexpr int N::peek(const T &);
#else
  template<class T> friend constexpr int peek(const T &);
#endif
};
S<int> s;
}
}
#ifdef CHECK
namespace N {
template<class T> constexpr int peek(const T &) {
  if constexpr (requires { ::N::I::S<T>::secret; }) return 1; else return 0;
}
}
#ifdef B
static_assert(N::peek(0) == 1);
#else
static_assert(N::peek(0) == 0);
#endif
#endif
