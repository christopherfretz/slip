// std: c++20
#include "side.h"
// WP-211 FR1 (Q4 matrix inline-inl): S in inline N::J, peek in inline N::I.
namespace N {
inline namespace I {
  template<class T> constexpr int peek(const T &);
}
inline namespace J {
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
namespace N { inline namespace I {
  template<class T> constexpr int peek(const T &) {
    if constexpr (requires { ::N::J::S<T>::secret; }) return 1; else return 0;
  }
} }
#ifdef B
static_assert(N::I::peek(0) == 1);
#else
static_assert(N::I::peek(0) == 0);
#endif
#endif
