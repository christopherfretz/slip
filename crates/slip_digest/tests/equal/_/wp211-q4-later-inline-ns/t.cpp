// std: c++20
#include "side.h"
// Kiln WP-5193 certifies both friend spellings against the same declaration.
namespace N {
template<class T> int peek(const T &);
template<class V> class S {
#ifdef B
  template<class T> friend int N::peek(const T &);
#else
  template<class T> friend int peek(const T &);
#endif
};
inline namespace I {
  template<class T> int peek(const T &);
}
}
