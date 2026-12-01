#include "side.h"
struct Base { template <class> struct Z { int m; }; };
namespace n { struct S : Base {
#ifndef B
  template <class> struct Z { int m; };
#else
  template <class> struct h { int m; };
#endif
}; }
template <class> struct AI { using type = int; };
template <class T, template <class> class TT = T::template Z> struct TC { int v = 0; };
template <class T> using TCA = TC<T>;
int u = sizeof(TCA<n::S>);
