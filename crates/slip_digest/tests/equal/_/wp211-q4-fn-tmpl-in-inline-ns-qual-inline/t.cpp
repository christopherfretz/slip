// std: c++20
#include "side.h"
// WP-211 FR1 (MF2 positive): S and peek both directly in inline namespace N::I,
// qualified as N::I::peek (same home namespace I).
namespace N {
inline namespace I {
template<class T> constexpr int peek(const T &);
template<class V> class S {
  static constexpr int secret = 7;
#ifdef B
  template<class T> friend constexpr int N::I::peek(const T &);
#else
  template<class T> friend constexpr int peek(const T &);
#endif
};
}
}
#ifdef CHECK
namespace N { inline namespace I {
template<class T> constexpr int peek(const T &) {
  if constexpr (requires { ::N::I::S<T>::secret; }) return 1; else return 0;
}
} }
static_assert(N::I::peek(0) == 1);
#endif
