#include "side.h"
// WP-214 fix round 1 (review): a lambda in a mem-initializer and one in the body, values swapped.
#ifdef B
template<class T> struct S { int a, b; S() : a([]{ return 2; }()) { b = []{ return 1; }(); } };
#else
template<class T> struct S { int a, b; S() : a([]{ return 1; }()) { b = []{ return 2; }(); } };
#endif
