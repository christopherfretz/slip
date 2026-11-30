#include "side.h"
// §4.3 TypeView `DeducedTemplateSpecialization`: CTAD NTTP placeholder against int.
template <class T> struct A { T x; };
#ifdef B
template <int V> struct S {};
#else
template <A V> struct S {};
#endif
