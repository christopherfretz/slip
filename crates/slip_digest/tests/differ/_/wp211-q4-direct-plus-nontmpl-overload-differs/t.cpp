// std: c++20
#include "side.h"
// WP-211 FR1 (MF1 fail-closed): non-FunctionTemplate overload alongside direct FunctionTemplate in N.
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
