#include "side.h"
// A local class of a function template: its constructor is in the function template's unit. Indeterminate under WP-124 (kiln/pattern-mem-initializers); the pattern's mem-initializers are digested since WP-214 (spec/landed/digest/WP-214.md), so the change shows.
#ifdef B
#define X 2
#else
#define X 1
#endif
template<class T> void f() { struct L { int m; L() : m(X) { } }; L l; }
