#include "side.h"
// WP-214 fix round 1 variant: a member typedef of a non-dependent base M, `PP(1)` (A), vs the base it names, `::P(1)` (B), in a class without a dependent base. The class-scope step finds M::PP on each instantiation (clang 19: P=1 on both sides).
struct P { int w = 0; P() {} P(int) { w = 1; } };
struct M { typedef P PP; };
#ifdef B
template<class T> struct S : M, P { S() : ::P(1) {} };
#else
template<class T> struct S : M, P { S() : PP(1) {} };
#endif
S<int> s;
