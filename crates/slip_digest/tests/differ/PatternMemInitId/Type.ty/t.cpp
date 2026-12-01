#include "side.h"
// §9.5 PatternMemInitId `Type.ty`: the same argument given to another dependent base, written as a template-id (`ident` is None on both sides).
template<class T> struct Bs { Bs(); Bs(int); };
template<class T> struct Cs { Cs(); Cs(int); };
#ifdef B
template<class T> struct S : Bs<T>, Cs<T> { S() : Cs<T>(1) {} };
#else
template<class T> struct S : Bs<T>, Cs<T> { S() : Bs<T>(1) {} };
#endif
