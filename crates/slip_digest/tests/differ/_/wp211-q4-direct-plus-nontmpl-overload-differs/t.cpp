// std: c++20
#include "side.h"
// WP-211 FR1 (fail-closed pin, MF1): non-FunctionTemplate overload alongside direct
// FunctionTemplate in N; clang++-19 gives both sides one meaning (both befriend
// template N::peek), while Slip fails closed on any non-FunctionTemplate entry.
namespace N {
int peek(int);
template<class T> int peek(const T &);
template<class V> class S {
#ifdef B
  template<class T> friend int N::peek(const T &);
#else
  template<class T> friend int peek(const T &);
#endif
};
}
