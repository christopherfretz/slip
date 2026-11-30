#include "side.h"
// §4.3 TypeView `DependentName.keyword`: typename against struct.
#ifdef B
template <class T> struct S { struct T::x m; };
#else
template <class T> struct S { typename T::x m; };
#endif
