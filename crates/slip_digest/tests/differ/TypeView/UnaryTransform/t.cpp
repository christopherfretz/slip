#include "side.h"
// §4.3 TypeView `UnaryTransform`.
#ifdef B
template <class T> struct S { T m; };
#else
template <class T> struct S { __remove_cv(T) m; };
#endif
