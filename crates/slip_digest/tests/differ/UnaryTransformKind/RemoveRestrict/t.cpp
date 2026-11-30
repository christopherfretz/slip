#include "side.h"
// §4.3 UnaryTransformKind `RemoveRestrict`: `__remove_restrict(T)` against `__remove_volatile(T)`.
#ifdef B
template <class T> struct S { __remove_volatile(T) m; };
#else
template <class T> struct S { __remove_restrict(T) m; };
#endif
