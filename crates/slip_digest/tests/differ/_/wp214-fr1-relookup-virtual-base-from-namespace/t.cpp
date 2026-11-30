#include "side.h"
// WP-214 fix round 1 variant: `P(1)` (A) vs `::P(1)` (B), where P is no base of S at the definition (found by ordinary lookup) and T1 : virtual P supplies it, with a member typedef Q P.
struct P { int w = 0; P() {} P(int) { w = 1; } };
struct Q { int w = 0; Q() {} Q(int) { w = 2; } };
struct T1 : virtual P { typedef Q P; };
#ifdef B
template<class T> struct S : T, Q { S() : ::P(1) {} };
#else
template<class T> struct S : T, Q { S() : P(1) {} };
#endif
S<T1> s;
