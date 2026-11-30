#include "side.h"
// §9.5 PatternMemInitId `Type.ident`: the same base type written as an identifier found by lookup that each instantiation repeats (A, the injected-class-name through a dependent base's alias) vs as a qualified name bound at the definition (B).
struct P { P(); P(int); };
template<class T> struct S : P {
#ifdef B
  S() : ::P(1) {}
#else
  S() : P(1) {}
#endif
};
