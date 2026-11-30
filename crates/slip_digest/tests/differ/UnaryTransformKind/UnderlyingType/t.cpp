#include "side.h"
// §4.3 UnaryTransformKind `UnderlyingType`: `__underlying_type(T)` against `__add_lvalue_reference(T)`.
#ifdef B
template <class T> struct S { __add_lvalue_reference(T) m; };
#else
template <class T> struct S { __underlying_type(T) m; };
#endif
