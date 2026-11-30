// std: c++20
#include "side.h"
// WP-211 follow-up (WB1 bug class, operator template): plain class S in N with
// inline N::I::operator+ before direct N::operator+; clang++-19 befriends N::operator+
// for A and N::I::operator+ for B.
namespace N {
struct Tag {};
inline namespace I {
  template<class T> int operator+(Tag, const T &);
}
template<class T> int operator+(Tag, const T &);
class S {
  static constexpr int secret = 7;
#ifdef B
  template<class T> friend int N::operator+(Tag, const T &);
#else
  template<class T> friend int operator+(Tag, const T &);
#endif
};
}
