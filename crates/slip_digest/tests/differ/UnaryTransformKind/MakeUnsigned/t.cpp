#include "side.h"
// §4.3 UnaryTransformKind `MakeUnsigned`: `__make_unsigned(T)` against `__remove_all_extents(T)`.
#ifdef B
template <class T> struct S { __remove_all_extents(T) m; };
#else
template <class T> struct S { __make_unsigned(T) m; };
#endif
