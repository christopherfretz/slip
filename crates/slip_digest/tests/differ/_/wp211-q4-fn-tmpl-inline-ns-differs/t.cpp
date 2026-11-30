// std: c++20
#include "side.h"
// WP-211 (Q4 meaning change): unqualified friend fn template in N declares N::peek,
// whereas qualified N::peek befriends N::I::peek in an inline namespace.
namespace N {
inline namespace I {
  template<class T> int peek(const T &);
}
template<class V> struct S {
#ifdef B
  template<class T> friend int N::peek(const T &);
#else
  template<class T> friend int peek(const T &);
#endif
};
}
