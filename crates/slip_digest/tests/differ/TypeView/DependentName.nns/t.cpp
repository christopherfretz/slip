#include "side.h"
// §4.3 TypeView `DependentName.nns`.
#ifdef B
template <class T, class U> struct S { typename U::x m; };
#else
template <class T, class U> struct S { typename T::x m; };
#endif
