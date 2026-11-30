#include "side.h"
// [temp.local]/7 against a renamed out-of-line parameter: A's U is the member typedef (Z), B's V is the parameter (W)
struct Z { int w=0; Z(){} Z(int){w=1;} };
struct W { int w=0; W(){} W(int){w=2;} };
template<class T> struct S : Z, T { typedef Z U; S(); };
#ifdef B
template<class V> S<V>::S() : V(1) {}
#else
template<class U> S<U>::S() : U(1) {}
#endif
S<W> s;
