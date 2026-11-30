// std: c++20
#include "side.h"
// WP-211 FR1 (MF2 positive): home_namespace climbs enclosing class Outer to N.
namespace N {
template<class T> constexpr int peek(const T &);
struct Outer {
  template<class V> struct Inner {
    static constexpr int secret = 7;
#ifdef B
    template<class T> friend constexpr int N::peek(const T &);
#else
    template<class T> friend constexpr int peek(const T &);
#endif
  };
};
}
#ifdef CHECK
namespace N {
template<class T> constexpr int peek(const T &) {
  if constexpr (requires { ::N::Outer::Inner<T>::secret; }) return 1; else return 0;
}
}
static_assert(N::peek(0) == 1);
#endif
