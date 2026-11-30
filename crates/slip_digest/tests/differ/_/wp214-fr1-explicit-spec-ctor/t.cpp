#include "side.h"
// WP-214 fix round 1 (review): an explicit specialization of a class template's constructor, defined with `template<>`.
template<class T> struct S { int x; S(); };
#ifdef B
template<> S<int>::S() : x(2) {}
#else
template<> S<int>::S() : x(1) {}
#endif
