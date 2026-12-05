#include "side.h"
// WP-214 variant: a lambda in a pattern mem-initializer, its body changed.
#ifdef B
template<class T> struct S { int a; S() : a([] { return 2; }()) {} };
#else
template<class T> struct S { int a; S() : a([] { return 1; }()) {} };
#endif
