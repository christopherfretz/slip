#include "side.h"
// As mem-initializer-out-of-class, instantiated and defined. Indeterminate under WP-124 (kiln/pattern-mem-initializers); the pattern's mem-initializers are digested since WP-214 (spec/landed/digest/WP-214.md), so the change shows.
#ifdef B
#define X 2
#else
#define X 1
#endif
template<class T> struct S { int m; S(); };
template<class T> S<T>::S() : m(X) { }
S<int> s;
