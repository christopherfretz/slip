#include "side.h"
// §4.3 UnaryTransformKind `RemoveVolatile`: `__remove_volatile(T)` against `__underlying_type(T)`.
#ifdef B
template <class T> struct S { __underlying_type(T) m; };
#else
template <class T> struct S { __remove_volatile(T) m; };
#endif
