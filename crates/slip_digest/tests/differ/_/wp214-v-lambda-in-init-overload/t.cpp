#include "side.h"
// WP-214 variant: a lambda in a pattern mem-initializer whose body calls g(1); side B adds a better overload before the template, so the lambda binds g(int), not g(long).
int g(long);
#ifdef B
int g(int);
#endif
template<class T> struct S { int a; S() : a([] { return g(1); }()) {} };
