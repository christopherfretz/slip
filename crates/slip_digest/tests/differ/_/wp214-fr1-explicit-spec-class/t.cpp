#include "side.h"
// WP-214 fix round 1 (review): a constructor of an explicit specialization of a class template.
template<class T> struct S;
#ifdef B
template<> struct S<int> { int x; S() : x(2) {} };
#else
template<> struct S<int> { int x; S() : x(1) {} };
#endif
