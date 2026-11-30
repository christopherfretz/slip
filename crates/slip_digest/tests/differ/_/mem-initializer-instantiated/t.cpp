#include "side.h"
// The instantiation S<int>::S() and its definition hold their own list. Indeterminate under WP-124 (kiln/pattern-mem-initializers); the pattern's mem-initializers are digested since WP-214 (spec/landed/digest/WP-214.md), so the change shows.
#ifdef B
#define X 2
#else
#define X 1
#endif
template<class T> struct S { int m; S() : m(X) { } };
S<int> s;
