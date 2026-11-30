#include "side.h"
// §9.5 PatternMemInitId `Type`: a dependent base initialised (A) vs a member (B).
template<class T> struct Bs { Bs(); Bs(int); };
#ifdef B
template<class T> struct S : Bs<T> { int a; S() : a(1) {} };
#else
template<class T> struct S : Bs<T> { int a; S() : Bs<T>(1) {} };
#endif
