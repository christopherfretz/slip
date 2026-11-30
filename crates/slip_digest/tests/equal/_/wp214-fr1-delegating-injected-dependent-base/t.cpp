#include "side.h"
// WP-214 fix round 1 variant: a delegating constructor naming the class by its injected-class-name `S(1)` (A) vs `S<T>(1)` (B), in a class with a dependent base T whose instantiation T1 has a member typedef S. The class-scope step finds S's own injected-class-name before any base, so no instantiation finds another S (clang 19: both sides run S(int)).
struct T1 { int w = 0; typedef T1 S; };
template<class T> struct S : T {
  int v = 0;
  S(int) { v = 1; }
#ifdef B
  S() : S<T>(1) {}
#else
  S() : S(1) {}
#endif
};
S<T1> s;
