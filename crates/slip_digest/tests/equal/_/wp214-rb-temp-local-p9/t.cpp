#include "side.h"
// [temp.local]/9: a member of a non-dependent base hides a template parameter of the same name
struct Z { int w=0; Z(){} Z(int){w=1;} };
struct W { int w=0; W(){} W(int){w=2;} };
struct Mb { typedef Z X; };
template<class X> struct S : Mb, Z, X {
#ifdef B
  S() : Z(1) {}
#else
  S() : X(1) {}
#endif
};
S<W> s;
