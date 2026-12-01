#include "side.h"
// A base initialised by a pack expansion. Indeterminate under WP-124 (kiln/pattern-mem-initializers); the pattern's mem-initializers are digested since WP-214 (spec/landed/digest/WP-214.md), so the change shows.
#ifdef B
#define X 2
#else
#define X 1
#endif
struct A1 { A1(int); };
template<class... Ts> struct V : Ts... { V() : Ts(X)... { } };
