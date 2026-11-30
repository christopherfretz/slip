#include "side.h"
// §4.6 Nns `Identifier.prefix`: T::a:: against U::a::.
#ifdef B
template <class T, class U> struct S { typename U::a::x m; };
#else
template <class T, class U> struct S { typename T::a::x m; };
#endif
