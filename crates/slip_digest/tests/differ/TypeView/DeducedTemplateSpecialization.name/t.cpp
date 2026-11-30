#include "side.h"
// §4.3 TypeView `DeducedTemplateSpecialization.name`: A against K.
template <class T> struct A { T x; }; template <class T> struct K { T x; };
#ifdef B
template <K V> struct S {};
#else
template <A V> struct S {};
#endif
