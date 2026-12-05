// std: c++20
#include "side.h"
// WP-211 follow-up (WB1 bug class, non-template operator): plain class S in N with
// inline N::I::operator+ before direct N::operator+; clang++-19 befriends N::operator+
// for A and N::I::operator+ for B.
namespace N {
struct Tag {};
inline namespace I {
  int operator+(Tag, int);
}
int operator+(Tag, int);
class S {
  static constexpr int secret = 7;
#ifdef B
  friend int N::operator+(Tag, int);
#else
  friend int operator+(Tag, int);
#endif
};
}
