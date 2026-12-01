#include "side.h"
// §9.5 PatternMemInitArgs `List.0`: the braced list's element changed.
#ifdef B
template<class T> struct S { int a; S() : a{2} {} };
#else
template<class T> struct S { int a; S() : a{1} {} };
#endif
