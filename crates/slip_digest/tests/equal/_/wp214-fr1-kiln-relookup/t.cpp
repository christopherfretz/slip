#include "side.h"
// WP-214 fix round 1 (review): `P(1)` (an identifier Kiln looks up again in S<T1>, where T1::P names T1) vs `::P(1)`. Clang 19 binds P at the definition: P=1 T1=0 on both sides.
struct P { int w = 0; P() {} P(int) { w = 1; } };
struct T1 { int w = 0; T1() {} T1(int) { w = 2; } typedef T1 P; };
#ifdef B
template<class T> struct S : T, P { S() : ::P(1) {} };
#else
template<class T> struct S : T, P { S() : P(1) {} };
#endif
S<T1> s;
