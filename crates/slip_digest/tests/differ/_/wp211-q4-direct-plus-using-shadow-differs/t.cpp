// std: c++20
#include "side.h"
// WP-211 FR1 (fail-closed pin, MF1): UsingShadow alongside direct FunctionTemplate in N;
// clang++-19 gives both sides one meaning (both befriend direct N::peek(const T&)),
// while Slip fails closed on any UsingShadow entry in lookup_local(N, peek).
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
