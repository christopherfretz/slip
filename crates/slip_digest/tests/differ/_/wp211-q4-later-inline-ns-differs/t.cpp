// std: c++20
#include "side.h"
// WP-211 FR1 (MF1 fail-closed): inline namespace N::I::peek declared after S.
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
