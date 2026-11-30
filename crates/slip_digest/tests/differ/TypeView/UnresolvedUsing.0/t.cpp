#include "side.h"
// §4.3 TypeView `UnresolvedUsing.0`: two unresolved using-declarations.
#ifdef B
template <class T> struct S : T { using typename T::a; using typename T::b; b m; };
#else
template <class T> struct S : T { using typename T::a; using typename T::b; a m; };
#endif
