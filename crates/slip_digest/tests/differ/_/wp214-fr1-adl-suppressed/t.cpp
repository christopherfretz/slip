#include "side.h"
// WP-214 fix round 1 (review): `f(T())` (ADL at the instantiation) vs `(f)(T())` (no ADL): S<N::X> calls N::f vs ::f(...).
namespace N { struct X {}; int f(X); }
int f(...);
#ifdef B
template<class T> struct S { int a; S() : a((f)(T())) {} };
#else
template<class T> struct S { int a; S() : a(f(T())) {} };
#endif
