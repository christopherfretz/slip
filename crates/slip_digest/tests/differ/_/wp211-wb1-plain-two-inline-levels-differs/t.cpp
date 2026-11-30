// std: c++20
#include "side.h"
// WP-211 follow-up (WB1 bug class, two inline levels): plain class S in N with
// N::I1::I2::peek before direct N::peek; clang++-19 befriends N::peek for A and
// N::I1::I2::peek for B.
namespace N {
inline namespace I1 {
  inline namespace I2 {
    template<class T> int peek(const T &);
  }
}
template<class T> int peek(const T &);
class S {
  static constexpr int secret = 7;
#ifdef B
  template<class T> friend int N::peek(const T &);
#else
  template<class T> friend int peek(const T &);
#endif
};
}
