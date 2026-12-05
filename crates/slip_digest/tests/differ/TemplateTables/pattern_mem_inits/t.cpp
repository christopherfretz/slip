#include "side.h"
// §9.5 TemplateTables `pattern_mem_inits` (WP-214): a constructor definition in a template; the pattern's mem-initializer changes.
#ifdef B
template<class T> struct S { int m; S() : m(2) {} };
#else
template<class T> struct S { int m; S() : m(1) {} };
#endif
