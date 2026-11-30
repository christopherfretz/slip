#include "side.h"
// WP-106 FR2 / Kiln WP-3735: non-dependent cv and _Atomic typeof_unqual via macro stays equal and determinate.
#define UNQUAL(X) __typeof_unqual__(X)
#ifdef B
template <class T> struct S { int *p; int v; int a; _Atomic(int) *ap; };
#else
template <class T> struct S { UNQUAL(int *) p; UNQUAL(const int) v; UNQUAL(_Atomic(int)) a; UNQUAL(_Atomic(int) *) ap; };
#endif
