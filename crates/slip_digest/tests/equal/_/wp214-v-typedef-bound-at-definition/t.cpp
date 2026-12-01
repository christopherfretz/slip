#include "side.h"
// WP-214 variant: `X(1)` with X a namespace typedef for the base P (A) vs `P(1)` (B), in a class with a dependent base T whose instantiation T1 has a member typedef X naming T1. Clang binds X at the definition, so S<T1>() initialises P on both sides; the pattern is equal (`Type.ident` is out, WP-214 fix round 2) and so is the instantiation's list.
struct P { P(); P(int); };
struct T1 { T1(); T1(int); typedef T1 X; };
typedef P X;
#ifdef B
template<class T> struct S : T, P { S() : P(1) {} };
#else
template<class T> struct S : T, P { S() : X(1) {} };
#endif
S<T1> s;
