#include "side.h"
struct Base { struct X { int m; }; };
namespace n { struct S : Base {
#ifndef B
  struct X { int m; };
#else
  struct h { int m; };
#endif
}; }
template <class T, class U> concept C = sizeof(U) > 0;
template <class T> int fb() { auto g = [](C<typename T::X> auto x) { return x; }; return g(0); }
int u = fb<n::S>();
