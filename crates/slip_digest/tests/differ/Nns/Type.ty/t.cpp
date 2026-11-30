#include "side.h"
// §4.6 Nns `Type.ty`: T:: against U::.
#ifdef B
template <class T, class U> struct S { typename U::x m; };
#else
template <class T, class U> struct S { typename T::x m; };
#endif
