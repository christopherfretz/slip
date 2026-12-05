#include "side.h"
// §4.3 UnaryTransformKind `RemoveReference`: `__remove_reference_t(T)` against `__remove_restrict(T)`.
#ifdef B
template <class T> struct S { __remove_restrict(T) m; };
#else
template <class T> struct S { __remove_reference_t(T) m; };
#endif
