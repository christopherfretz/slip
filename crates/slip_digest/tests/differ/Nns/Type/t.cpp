#include "side.h"
// §4.6 Nns `Type`: type qualifier against identifier qualifier.
#ifdef B
template <class T> struct S { typename T::a::x m; };
#else
template <class T> struct S { typename T::x m; };
#endif
