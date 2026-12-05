#include "side.h"
// §9.5 PatternMemInit `init`: the same member initialised by another argument.
#ifdef B
template<class T> struct S { int a; S() : a(2) {} };
#else
template<class T> struct S { int a; S() : a(1) {} };
#endif
