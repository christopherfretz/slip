#include "side.h"
// WP-214 fix round 1 variant: a base named through a member using-declaration, `using M::PP; ... PP(1)` (A), vs `::P(1)` (B), in a class with a dependent base T whose instantiation T1 has its own PP. The class's own member PP is found before any base (clang 19: P=1 Q=0 on both sides).
struct P { int w = 0; P() {} P(int) { w = 1; } };
struct Q { int w = 0; Q() {} Q(int) { w = 2; } };
struct M { typedef P PP; };
struct T1 { typedef Q PP; };
#ifdef B
template<class T> struct S : T, M, P, Q { using M::PP; S() : ::P(1) {} };
#else
template<class T> struct S : T, M, P, Q { using M::PP; S() : PP(1) {} };
#endif
S<T1> s;
