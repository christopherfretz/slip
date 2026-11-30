#include "side.h"
// §4.3 UnaryTransformKind `AddPointer`: `__add_pointer(T)` against `__add_rvalue_reference(T)`.
#ifdef B
template <class T> struct S { __add_rvalue_reference(T) m; };
#else
template <class T> struct S { __add_pointer(T) m; };
#endif
