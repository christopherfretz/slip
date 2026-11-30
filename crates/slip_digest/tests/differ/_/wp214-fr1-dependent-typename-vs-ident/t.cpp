#include "side.h"
// WP-214 fix round 1 variant: `T::Bx(1)` (a dependent base, A) vs `Bx(1)` (the non-dependent base ::Bx, found by an identifier, B): S<T1> initialises T1::Bx vs ::Bx (clang 19: TB=1 B=0 vs TB=0 B=1).
struct Bx { int w = 0; Bx() {} Bx(int) { w = 1; } };
struct T1 { struct Bx { int w = 0; Bx() {} Bx(int) { w = 1; } }; };
#ifdef B
template<class T> struct S : T::Bx, ::Bx { S() : Bx(1) {} };
#else
template<class T> struct S : T::Bx, ::Bx { S() : T::Bx(1) {} };
#endif
S<T1> s;
