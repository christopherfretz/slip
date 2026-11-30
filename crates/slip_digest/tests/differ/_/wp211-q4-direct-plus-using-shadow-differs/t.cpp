// std: c++20
#include "side.h"
// WP-211 FR1 (MF1 fail-closed): UsingShadow alongside direct FunctionTemplate in N.
namespace M {
template<class T> int peek(T, T);
}
namespace N {
using M::peek;
template<class T> int peek(const T &);
template<class V> class S {
#ifdef B
  template<class T> friend int N::peek(const T &);
#else
  template<class T> friend int peek(const T &);
#endif
};
}
