#include "side.h"
// WP-214 fix round 1 (review): which constructor parameter an argument names.
#ifdef B
template<class T> struct S { int x; S(int a, int b) : x(b) {} };
#else
template<class T> struct S { int x; S(int a, int b) : x(a) {} };
#endif
