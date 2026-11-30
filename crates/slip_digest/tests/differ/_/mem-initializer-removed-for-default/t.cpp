#include "side.h"
// Removing the mem-initializer lets the default member initialiser apply: a change only the list shows. Indeterminate under WP-124 (kiln/pattern-mem-initializers); the pattern's mem-initializers are digested since WP-214 (spec/landed/digest/WP-214.md), so the change shows.
template<class T> struct S { int m = 3;
#ifdef B
  S() { }
#else
  S() : m(1) { }
#endif
};
