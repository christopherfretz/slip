#include "side.h"
// As mem-initializer-member-class, instantiated and defined: O<int>::I::I() is determinate. Indeterminate under WP-124 (kiln/pattern-mem-initializers); the pattern's mem-initializers are digested since WP-214 (spec/landed/digest/WP-214.md), so the change shows.
#ifdef B
#define X 2
#else
#define X 1
#endif
template<class T> struct O { struct I { int m; I() : m(X) { } }; };
O<int>::I i;
