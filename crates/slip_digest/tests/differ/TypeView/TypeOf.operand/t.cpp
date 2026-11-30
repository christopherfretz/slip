#include "side.h"
// §4.3 TypeView `TypeOf.operand`.
#ifdef B
template <class T> struct S { T x; __typeof__(x + 1) m; };
#else
template <class T> struct S { T x; __typeof__(x) m; };
#endif
