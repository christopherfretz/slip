#include "side.h"
// §9.5 PatternMemInitId `Type.ident`: the same base type written as an identifier that each instantiation looks up again (A, the injected-class-name of the base P, in a class whose dependent base T can declare another P: differ/_/wp214-fr1-relookup-virtual-dominance) vs as a qualified name bound at the definition (B). Without the dependent base, the identifier is bound and not written (equal/_/wp214-fr1-requalified-meminit-only).
struct P { P(); P(int); };
template<class T> struct S : T, P {
#ifdef B
  S() : ::P(1) {}
#else
  S() : P(1) {}
#endif
};
