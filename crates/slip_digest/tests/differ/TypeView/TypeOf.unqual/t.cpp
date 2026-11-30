#include "side.h"
// §4.3 TypeView `TypeOf.unqual`: typeof against typeof_unqual.
#ifdef B
template <class T> struct S { T x; __typeof_unqual__(x) m; };
#else
template <class T> struct S { T x; __typeof__(x) m; };
#endif
