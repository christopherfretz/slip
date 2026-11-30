#include "side.h"
// WP-214 fix round 1 (review): `P(1)` vs `::P(1)` where the dependent base's instantiation T1 has a nested class P that is no base. Clang 19 binds P at the definition: both sides initialise ::P.
struct P { int w = 0; P() {} P(int) { w = 1; } };
struct T1 { struct P { P(int); }; };
#ifdef B
template<class T> struct S : T, ::P { S() : ::P(1) {} };
#else
template<class T> struct S : T, ::P { S() : P(1) {} };
#endif
S<T1> s;
