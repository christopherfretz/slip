#include "side.h"
// §4.3 TypeView `UnaryTransform.base`.
#ifdef B
template <class T, class U> struct S { __remove_cv(U) m; };
#else
template <class T, class U> struct S { __remove_cv(T) m; };
#endif
