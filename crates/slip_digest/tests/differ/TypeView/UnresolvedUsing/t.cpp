#include "side.h"
// §4.3 TypeView `UnresolvedUsing`.
#ifdef B
template <class T> struct S : T { using typename T::a; int m; };
#else
template <class T> struct S : T { using typename T::a; a m; };
#endif
