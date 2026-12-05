#include "side.h"
// As mem-initializer-constructor-template, with a specialisation defined: P::P<int>(int) is determinate. Indeterminate under WP-124 (kiln/pattern-mem-initializers); the pattern's mem-initializers are digested since WP-214 (spec/landed/digest/WP-214.md), so the change shows.
#ifdef B
#define X 2
#else
#define X 1
#endif
struct P { int m; template<class U> P(U) : m(X) { } };
P p(1);
