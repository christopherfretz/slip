#include "side.h"
// WP-214 fix round 1 variant: `P(1)` (A) vs `::P(1)` (B) with the virtual base P of S, where the dependent base T1 : virtual P declares typedef Q P.
struct P { int w = 0; P() {} P(int) { w = 1; } };
struct Q { int w = 0; Q() {} Q(int) { w = 2; } };
struct T1 : virtual P { typedef Q P; };
#ifdef B
template<class T> struct S : T, virtual P, Q { S() : ::P(1) {} };
#else
template<class T> struct S : T, virtual P, Q { S() : P(1) {} };
#endif
S<T1> s;
