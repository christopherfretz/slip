#include "side.h"
// An abbreviated constructor template: its invented head is open at the definition. Indeterminate under WP-124 (kiln/pattern-mem-initializers); the pattern's mem-initializers are digested since WP-214 (spec/landed/digest/WP-214.md), so the change shows.
#ifdef B
#define X 2
#else
#define X 1
#endif
struct P { int m; P(auto) : m(X) { } };
