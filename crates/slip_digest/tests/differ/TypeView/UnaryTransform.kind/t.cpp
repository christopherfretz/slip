#include "side.h"
// §4.3 TypeView `UnaryTransform.kind`.
#ifdef B
template <class T> struct S { __remove_const(T) m; };
#else
template <class T> struct S { __remove_cv(T) m; };
#endif
