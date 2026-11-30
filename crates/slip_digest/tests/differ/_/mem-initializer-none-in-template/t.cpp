#include "side.h"
// No ctor-initializer: Kiln records the empty list (colon None) for it, so the body change shows (indeterminate under WP-124, kiln/pattern-mem-initializers; spec/landed/digest/WP-214.md).
#ifdef B
#define X 2
#else
#define X 1
#endif
template<class T> struct S { int m; S() { m = X; } };
