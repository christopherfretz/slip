// std: c++20
#include "side.h"
// WP-211 FR1 (WA-1 / MF1): inline N::I::peek before direct N::peek, uninstantiated S.
namespace N {
inline namespace I {
  template<class T> constexpr int peek(const T &);
}
template<class T> constexpr int peek(const T &);
template<class V> class S {
  static constexpr int secret = 7;
#ifdef B
  template<class T> friend constexpr int N::peek(const T &);
#else
  template<class T> friend constexpr int peek(const T &);
#endif
};
}
#ifdef CHECK
namespace N { inline namespace I {
  template<class T> constexpr int peek(const T &) {
    if constexpr (requires { ::N::S<T>::secret; }) return 1; else return 0;
  }
} }
#ifdef B
static_assert(N::I::peek(0) == 1);
#else
static_assert(N::I::peek(0) == 0);
#endif
#endif
