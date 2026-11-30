#include "side.h"
// WP-106 FR2 adversarial sweep (Axis 2 negative control: macro expansion):
// Concrete pointer / non-dependent cv-only typeof_unqual via macro stays equal and determinate.
#define UNQUAL(X) __typeof_unqual__(X)
#ifdef B
template <class T> struct S { T *p; int v; _Atomic(int) *ap; };
#else
template <class T> struct S { UNQUAL(T *) p; UNQUAL(const int) v; UNQUAL(_Atomic(int) *) ap; };
#endif
