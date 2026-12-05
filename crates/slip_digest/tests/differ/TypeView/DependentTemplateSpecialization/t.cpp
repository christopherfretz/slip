#include "side.h"
// §4.3 TypeView `DependentTemplateSpecialization`.
#ifdef B
template <class T> struct S { typename T::x m; };
#else
template <class T> struct S { typename T::template x<int> m; };
#endif
