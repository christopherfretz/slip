#include "side.h"
// [temp.local]/7: out of line, a member of the class template hides the template parameter
struct Z { int w=0; Z(){} Z(int){w=1;} };
struct W { int w=0; W(){} W(int){w=2;} };
template<class T> struct S : Z, T { typedef Z U; S(); };
#ifdef B
template<class U> S<U>::S() : Z(1) {}
#else
template<class U> S<U>::S() : U(1) {}
#endif
S<W> s;
