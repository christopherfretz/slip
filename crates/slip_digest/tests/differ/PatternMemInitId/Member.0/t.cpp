#include "side.h"
// §9.5 PatternMemInitId `Member.0`: a field (A) vs the IndirectField of an anonymous union's member (B).
#ifdef B
template<class T> struct S { int a; union { int u; }; S() : u(1) {} };
#else
template<class T> struct S { int a; union { int u; }; S() : a(1) {} };
#endif
