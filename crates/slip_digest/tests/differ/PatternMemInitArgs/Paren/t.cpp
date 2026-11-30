#include "side.h"
// §9.5 PatternMemInitArgs `Paren`: parentheses (A) vs a braced-init-list (B) around the same argument.
#ifdef B
template<class T> struct S { int a; S() : a{1} {} };
#else
template<class T> struct S { int a; S() : a(1) {} };
#endif
