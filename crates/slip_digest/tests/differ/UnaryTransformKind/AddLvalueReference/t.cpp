#include "side.h"
// §4.3 UnaryTransformKind `AddLvalueReference`: `__add_lvalue_reference(T)` against `__add_pointer(T)`.
#ifdef B
template <class T> struct S { __add_pointer(T) m; };
#else
template <class T> struct S { __add_lvalue_reference(T) m; };
#endif
