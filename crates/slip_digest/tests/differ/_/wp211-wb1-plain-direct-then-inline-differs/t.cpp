// std: c++20
#include "side.h"
// WP-211 follow-up (fail-closed pin, WB1 bug class): plain class S in N with direct
// N::peek declared before inline N::I::peek; clang++-19 gives both sides one meaning
// (both befriend direct N::peek by first-declared order), while Slip fails closed on
// any VIA_INLINE entry in lookup_local(N, peek).
namespace N {
template<class T> int peek(const T &);
inline namespace I {
  template<class T> int peek(const T &);
}
class S {
  static constexpr int secret = 7;
#ifdef B
  template<class T> friend int N::peek(const T &);
#else
  template<class T> friend int peek(const T &);
#endif
};
}
