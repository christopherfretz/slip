#include "side.h"
// A constructor template of a class that is not a template: Kiln keeps its list outside the AST too (in_template). Indeterminate under WP-124 (kiln/pattern-mem-initializers); the pattern's mem-initializers are digested since WP-214 (spec/landed/digest/WP-214.md), so the change shows.
#ifdef B
#define X 2
#else
#define X 1
#endif
struct P { int m; template<class U> P(U) : m(X) { } };
