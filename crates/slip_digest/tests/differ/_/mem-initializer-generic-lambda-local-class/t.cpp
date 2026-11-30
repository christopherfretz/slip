#include "side.h"
// A local class in a generic lambda's body (the call operator is a template). Indeterminate under WP-124 (kiln/pattern-mem-initializers); the pattern's mem-initializers are digested since WP-214 (spec/landed/digest/WP-214.md), so the change shows.
#ifdef B
#define X 2
#else
#define X 1
#endif
auto g = [](auto) { struct L { int m; L() : m(X) { } }; return 0; };
