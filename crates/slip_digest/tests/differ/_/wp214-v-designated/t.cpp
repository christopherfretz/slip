#include "side.h"
// WP-214 variant: a designated initializer in a braced pattern mem-initializer: .x vs .y.
struct A { int x, y; };
#ifdef B
template<class T> struct S { A a; S() : a{.y = 1} {} };
#else
template<class T> struct S { A a; S() : a{.x = 1} {} };
#endif
