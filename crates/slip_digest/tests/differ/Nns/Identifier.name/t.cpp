#include "side.h"
// §4.6 Nns `Identifier.name`: T::a:: against T::b::.
#ifdef B
template <class T> struct S { typename T::b::x m; };
#else
template <class T> struct S { typename T::a::x m; };
#endif
