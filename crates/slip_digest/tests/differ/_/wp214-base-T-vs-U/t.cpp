#include "side.h"
// WP-214: `Bs<T>(1)` vs `Bs<U>(1)`: two dependent bases of the same template, told apart by the canonical type (Type.ty).
template<class T> struct Bs { Bs(); Bs(int); };
#ifdef B
template<class T, class U> struct S : Bs<T>, Bs<U> { S() : Bs<U>(1) {} };
#else
template<class T, class U> struct S : Bs<T>, Bs<U> { S() : Bs<T>(1) {} };
#endif
