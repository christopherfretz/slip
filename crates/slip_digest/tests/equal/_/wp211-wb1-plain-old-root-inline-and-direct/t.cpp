// std: c++20
#include "side.h"
// WP-211 follow-up (WB1 variant): old-root migration (N::peek -> ::N::peek) in plain
// class S even when inline N::I::peek and direct N::peek both exist; both sides fall
// through to write_unresolved_friend_form with identical canonical NNS N and stay equal.
namespace N {
inline namespace I {
  template<class T> int peek(const T &);
}
template<class T> int peek(const T &);
class S {
#ifdef B
  template<class T> friend int ::N::peek(const T &);
#else
  template<class T> friend int N::peek(const T &);
#endif
};
}
