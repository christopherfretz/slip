#include "side.h"
// §9.5 PatternMemInits `inits`: side B adds a second mem-initializer to the pattern's list.
#ifdef B
template<class T> struct S { int a, b; S() : a(1), b(2) {} };
#else
template<class T> struct S { int a, b; S() : a(1) {} };
#endif
