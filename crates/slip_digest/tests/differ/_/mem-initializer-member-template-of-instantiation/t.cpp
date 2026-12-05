#include "side.h"
// A member class template of a class template whose specialisation is instantiated: A<int>::C<U> is still a pattern. Indeterminate under WP-124 (kiln/pattern-mem-initializers); the pattern's mem-initializers are digested since WP-214 (spec/landed/digest/WP-214.md), so the change shows.
#ifdef B
#define X 2
#else
#define X 1
#endif
template<class T> struct A { template<class U> struct C { int m; C() : m(X) { } }; };
A<int> a;
