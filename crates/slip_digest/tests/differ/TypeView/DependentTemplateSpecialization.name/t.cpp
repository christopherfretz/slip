#include "side.h"
// §4.3 TypeView `DependentTemplateSpecialization.name`.
#ifdef B
template <class T> struct S { typename T::template y<int> m; };
#else
template <class T> struct S { typename T::template x<int> m; };
#endif
