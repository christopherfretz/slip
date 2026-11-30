// std: c++20
#include "side.h"
// WP-211 FR1 (MF2 positive): out-of-line nested class template defined at global scope;
// semantic_parent climbs to home namespace N.
namespace N {
template<class T> constexpr int peek(const T &);
template<class U> struct Outer {
  template<class V> struct Inner;
};
}
template<class U>
template<class V>
struct N::Outer<U>::Inner {
  static constexpr int secret = 7;
#ifdef B
  template<class T> friend constexpr int N::peek(const T &);
#else
  template<class T> friend constexpr int peek(const T &);
#endif
};
#ifdef CHECK
namespace N {
template<class T> constexpr int peek(const T &) {
  if constexpr (requires { ::N::Outer<int>::Inner<T>::secret; }) return 1; else return 0;
}
}
static_assert(N::peek(0) == 1);
#endif
