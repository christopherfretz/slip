#include "side.h"
// WP-214 fix round 1 variant: `XX(1)` (A, a namespace typedef for X) vs `::XX(1)` (B) in a member class I that has no dependent base, of a class template O with the dependent base T.
struct X { int w = 0; X() {} X(int) { w = 1; } };
typedef X XX;
struct Y { int w = 0; Y() {} Y(int) { w = 2; } };
struct T1 { typedef Y XX; };
#ifdef B
template<class T> struct O : T { struct I : X, Y { I() : ::XX(1) {} }; };
#else
template<class T> struct O : T { struct I : X, Y { I() : XX(1) {} }; };
#endif
O<T1>::I i;
