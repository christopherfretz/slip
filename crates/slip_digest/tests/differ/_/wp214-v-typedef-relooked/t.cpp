#include "side.h"
// WP-214 variant: a typedef found outside a class with a dependent base, written as an identifier (Type with `ident`): side B's X names Q, not P.
struct P { P(); P(int); }; struct Q { Q(); Q(int); };
#ifdef B
typedef Q X;
#else
typedef P X;
#endif
template<class T> struct S : T, P, Q { S() : X(1) {} };
