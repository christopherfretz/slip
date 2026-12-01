#include "side.h"
struct Base { template <class> struct Z { int m; }; };
namespace n { struct S : Base {
#ifndef B
  template <class> struct Z { int m; };
#else
  template <class> struct h { int m; };
#endif
}; }
template <class T, template <class> class TT = T::template Z> int tf(T) { return 0; }
int u = tf(n::S{});
