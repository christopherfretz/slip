// std: c++20
#include "side.h"
// WP-211 FR1 (fail-closed pin, MF1): direct N::peek declared before inline N::I::peek;
// clang++-19 gives both sides one meaning (both befriend direct N::peek by first-declared
// order), while Slip fails closed on any VIA_INLINE entry in lookup_local(N, peek).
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
