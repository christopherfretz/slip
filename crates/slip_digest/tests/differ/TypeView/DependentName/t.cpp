#include "side.h"
// §4.3 TypeView `DependentName`.
#ifdef B
template <class T> struct S { T m; };
#else
template <class T> struct S { typename T::x m; };
#endif
