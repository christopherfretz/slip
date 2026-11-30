// std: c++20
#include "side.h"
// WP-211 follow-up (WB1 bug class, non-template function): plain class S in N with
// inline N::I::g(int) before direct N::g(int); clang++-19 befriends N::g for A and N::I::g for B.
namespace N {
inline namespace I {
  int g(int);
}
int g(int);
class S {
  static constexpr int secret = 7;
#ifdef B
  friend int N::g(int);
#else
  friend int g(int);
#endif
};
}
