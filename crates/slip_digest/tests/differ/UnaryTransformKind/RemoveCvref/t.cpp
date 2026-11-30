#include "side.h"
// §4.3 UnaryTransformKind `RemoveCvref`: `__remove_cvref(T)` against `__remove_extent(T)`.
#ifdef B
template <class T> struct S { __remove_extent(T) m; };
#else
template <class T> struct S { __remove_cvref(T) m; };
#endif
