#include "side.h"
// A constructor of a class template defined outside the class: the rule reads the definition, not the in-class declaration. Indeterminate under WP-124 (kiln/pattern-mem-initializers); the pattern's mem-initializers are digested since WP-214 (spec/landed/digest/WP-214.md), so the change shows.
#ifdef B
#define X 2
#else
#define X 1
#endif
template<class T> struct S { int m; S(); };
template<class T> S<T>::S() : m(X) { }
