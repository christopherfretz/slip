// std: c++20
#include "side.h"
// WP-211 FR1 (fail-closed pin, MF1): inline namespace N::I::peek declared after S;
// clang++-19 gives both sides one meaning (both befriend direct N::peek), while
// Slip fails closed on any VIA_INLINE entry in lookup_local(N, peek).
namespace N {
template<class T> int peek(const T &);
template<class V> class S {
#ifdef B
  template<class T> friend int N::peek(const T &);
#else
  template<class T> friend int peek(const T &);
#endif
};
inline namespace I {
  template<class T> int peek(const T &);
}
}
