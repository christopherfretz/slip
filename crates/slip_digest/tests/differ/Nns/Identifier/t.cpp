#include "side.h"
// §4.6 Nns `Identifier`: identifier qualifier against type qualifier.
#ifdef B
template <class T> struct S { typename T::x m; };
#else
template <class T> struct S { typename T::a::x m; };
#endif
