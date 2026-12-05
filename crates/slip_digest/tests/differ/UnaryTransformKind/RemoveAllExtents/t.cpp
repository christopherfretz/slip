#include "side.h"
// §4.3 UnaryTransformKind `RemoveAllExtents`: `__remove_all_extents(T)` against `__remove_const(T)`.
#ifdef B
template <class T> struct S { __remove_const(T) m; };
#else
template <class T> struct S { __remove_all_extents(T) m; };
#endif
