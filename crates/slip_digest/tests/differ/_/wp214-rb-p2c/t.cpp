#include "side.h"
// [temp.local]/9 against a renamed parameter: A's X is Mb::X (Z), B's V is the parameter (W)
struct Z { int w=0; Z(){} Z(int){w=1;} };
struct W { int w=0; W(){} W(int){w=2;} };
struct Mb { typedef Z X; };
#ifdef B
template<class V> struct S : Mb, Z, V { S() : V(1) {} };
#else
template<class X> struct S : Mb, Z, X { S() : X(1) {} };
#endif
S<W> s;
