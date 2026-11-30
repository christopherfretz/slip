#include "side.h"
// WP-214 fix round 1 (review): sizeof(T) of the outer template vs sizeof(U) of the inner.
#ifdef B
template<class T> struct O { template<class U> struct I { int x; I() : x(sizeof(U)) {} }; };
#else
template<class T> struct O { template<class U> struct I { int x; I() : x(sizeof(T)) {} }; };
#endif
