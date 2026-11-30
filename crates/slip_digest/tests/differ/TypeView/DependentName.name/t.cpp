#include "side.h"
// §4.3 TypeView `DependentName.name`.
#ifdef B
template <class T> struct S { typename T::y m; };
#else
template <class T> struct S { typename T::x m; };
#endif
