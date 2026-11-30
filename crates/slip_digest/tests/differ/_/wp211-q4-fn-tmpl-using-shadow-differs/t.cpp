// std: c++20
#include "side.h"
// WP-211 (Q4 meaning change): using M::peek in N; unqualified friend cannot befriend
// a using-declaration while qualified N::peek names M::peek.
namespace M { template<class T> int peek(const T &); }
namespace N {
using M::peek;
template<class V> struct S {
#ifdef B
  template<class T> friend int N::peek(const T &);
#else
  template<class T> friend int peek(const T &);
#endif
};
}
