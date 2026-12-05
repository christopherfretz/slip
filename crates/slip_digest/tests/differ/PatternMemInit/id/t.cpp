#include "side.h"
// §9.5 PatternMemInit `id`: the same initializer given to another member of the same type.
#ifdef B
template<class T> struct S { int a, b; S() : b(1) {} };
#else
template<class T> struct S { int a, b; S() : a(1) {} };
#endif
