#include "side.h"
// §9.5 PatternMemInitId `Member`: a member initialised (A) vs a base (B), with the same argument.
struct P { P(); P(int); };
#ifdef B
template<class T> struct S : P { int a; S() : P(1) {} };
#else
template<class T> struct S : P { int a; S() : a(1) {} };
#endif
