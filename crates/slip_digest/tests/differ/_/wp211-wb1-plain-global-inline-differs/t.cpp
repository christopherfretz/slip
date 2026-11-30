// std: c++20
#include "side.h"
// WP-211 follow-up (WB1 bug class, global scope): plain class S at global scope with
// inline ::I::peek before direct ::peek; clang++-19 befriends ::peek for A and ::I::peek for B.
inline namespace I {
  template<class T> int peek(const T &);
}
template<class T> int peek(const T &);
class S {
  static constexpr int secret = 7;
#ifdef B
  template<class T> friend int ::peek(const T &);
#else
  template<class T> friend int peek(const T &);
#endif
};
