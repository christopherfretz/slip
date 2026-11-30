#include "side.h"
// §4.3 UnaryTransformKind `RemoveExtent`: `__remove_extent(T)` against `__remove_pointer(T)`.
#ifdef B
template <class T> struct S { __remove_pointer(T) m; };
#else
template <class T> struct S { __remove_extent(T) m; };
#endif
