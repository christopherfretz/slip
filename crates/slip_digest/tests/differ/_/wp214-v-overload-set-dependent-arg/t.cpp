#include "side.h"
// WP-214 variant: a dependent call in a pattern mem-initializer; side B adds an overload visible to the definition's unqualified lookup, so S<int> calls f(int), not f(long) ([temp.dep.candidate]).
int f(long);
#ifdef B
int f(int);
#endif
template<class T> struct S { int a; S() : a(f(T())) {} };
