#include "side.h"
// §4.3 UnaryTransformKind `AddRvalueReference`: `__add_rvalue_reference(T)` against `__decay(T)`.
#ifdef B
template <class T> struct S { __decay(T) m; };
#else
template <class T> struct S { __add_rvalue_reference(T) m; };
#endif
