#include "side.h"
// §4.3 TypeView `TypeOf`.
#ifdef B
template <class T> struct S { T x; T m; };
#else
template <class T> struct S { T x; __typeof__(x) m; };
#endif
