#include "side.h"
// WP-214 variant (a stream that hashes less than what can change meaning): a non-dependent call in a pattern mem-initializer, bound at the definition; side B declares a better overload before the template, so `f(1)` binds f(int), not f(long).
int f(long);
#ifdef B
int f(int);
#endif
template<class T> struct S { int a; S() : a(f(1)) {} };
