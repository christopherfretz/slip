#include "side.h"
// WP-214 fix round 1 (review): `P(1)` vs `::P(1)` where T1 has a member typedef P naming Q, another base of S<T1>. Clang 19 binds P at the definition: both sides initialise ::P (P=1, Q=0).
struct P { int w = 0; P() {} P(int) { w = 1; } };
struct Q { int w = 0; Q() {} Q(int) { w = 2; } };
struct T1 { typedef Q P; };
#ifdef B
template<class T> struct S : T, ::P, Q { S() : ::P(1) {} };
#else
template<class T> struct S : T, ::P, Q { S() : P(1) {} };
#endif
S<T1> s;
