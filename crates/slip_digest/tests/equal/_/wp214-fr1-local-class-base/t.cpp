#include "side.h"
// WP-214 fix round 1 variant: a local class of a function template, `X(1)` (A, the injected-class-name of its base) vs `::X(1)` (B): no dependent base, so each instantiation finds X again (clang 19: X=1 Y=0 on both sides).
struct X { int w = 0; X() {} X(int) { w = 1; } };
struct Y { int w = 0; Y() {} Y(int) { w = 2; } };
template<class T> void f() {
#ifdef B
  struct M : X, Y { M() : ::X(1) {} };
#else
  struct M : X, Y { M() : X(1) {} };
#endif
  M m;
}
template void f<int>();
