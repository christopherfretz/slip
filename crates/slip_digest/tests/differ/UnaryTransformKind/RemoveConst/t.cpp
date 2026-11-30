#include "side.h"
// §4.3 UnaryTransformKind `RemoveConst`: `__remove_const(T)` against `__remove_cv(T)`.
#ifdef B
template <class T> struct S { __remove_cv(T) m; };
#else
template <class T> struct S { __remove_const(T) m; };
#endif
