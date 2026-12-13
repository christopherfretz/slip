// std: c++20
#include "side.h"
// Kiln WP-5193 certifies both friend spellings against the same declaration.
namespace N {
template<class T> constexpr int peek(const T &);
inline namespace I {
  template<class T> constexpr int peek(const T &);
}
template<class V> class S {
  static constexpr int secret = 7;
#ifdef B
  template<class T> friend constexpr int N::peek(const T &);
#else
  template<class T> friend constexpr int peek(const T &);
#endif
};
S<int> s;
}
