// std: c++20
#include "side.h"
// WP-211 FR1 (MF1 fail-closed): direct N::peek declared before inline N::I::peek;
// any VIA_INLINE entry in lookup_local(N, peek) fails closed.
namespace N {
template<class T> constexpr int peek(const T &);
inline namespace I {
  template<class T> constexpr int peek(const T &);
}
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
