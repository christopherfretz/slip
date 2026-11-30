#include "side.h"
// §9.5 PatternMemInitId `Type.ident` (out, WP-214 fix round 2): the same base type written as an identifier (A, the injected-class-name of the base P) vs as a qualified name (B), in a class with a dependent base T. The name is bound at the definition ([temp.res.general]) whatever T declares, so the two are equal.
struct P { P(); P(int); };
template<class T> struct S : T, P {
#ifdef B
  S() : ::P(1) {}
#else
  S() : P(1) {}
#endif
};
