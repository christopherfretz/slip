// std: c++20
#include "side.h"
// WP-211 follow-up (WB1, noinst): plain class S in N (unused) with inline N::I::peek
// declared before direct N::peek; clang++-19 befriends N::peek for A and N::I::peek for B.
namespace N {
inline namespace I {
  template<class T> constexpr int peek(const T &);
}
template<class T> constexpr int peek(const T &);
class S {
  static constexpr int secret = 7;
#ifdef B
  template<class T> friend constexpr int N::peek(const T &);
#else
  template<class T> friend constexpr int peek(const T &);
#endif
};
}
#ifdef CHECK
namespace N { inline namespace I {
  template<class T> constexpr int peek(const T &) {
    if constexpr (requires { T::secret; }) return 1; else return 0;
  }
} }
#ifdef B
static_assert(N::I::peek(N::S{}) == 1);
#else
static_assert(N::I::peek(N::S{}) == 0);
#endif
#endif
