#include "side.h"
// §4.3 UnaryTransformKind `RemoveCv`: `__remove_cv(T)` against `__remove_cvref(T)`.
#ifdef B
template <class T> struct S { __remove_cvref(T) m; };
#else
template <class T> struct S { __remove_cv(T) m; };
#endif
