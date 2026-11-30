#include "side.h"
// WP-214: a delegating constructor in a class template whose target is chosen by the argument: S(1) picks S(int), S(1L) S(long).
#ifdef B
template<class T> struct S { int m; S(int); S(long); S() : S(1L) {} };
#else
template<class T> struct S { int m; S(int); S(long); S() : S(1) {} };
#endif
