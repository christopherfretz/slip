#include "side.h"
// A constructor of a class template partial specialisation. Indeterminate under WP-124 (kiln/pattern-mem-initializers); the pattern's mem-initializers are digested since WP-214 (spec/landed/digest/WP-214.md), so the change shows.
#ifdef B
#define X 2
#else
#define X 1
#endif
template<class T> struct S;
template<class T> struct S<T*> { int m; S() : m(X) { } };
