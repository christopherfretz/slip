#include "side.h"
// §4.3 UnaryTransformKind `RemovePointer`: `__remove_pointer(T)` against `__remove_reference_t(T)`.
#ifdef B
template <class T> struct S { __remove_reference_t(T) m; };
#else
template <class T> struct S { __remove_pointer(T) m; };
#endif
