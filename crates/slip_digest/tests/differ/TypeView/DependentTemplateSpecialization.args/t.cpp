#include "side.h"
// §4.3 TypeView `DependentTemplateSpecialization.args`.
#ifdef B
template <class T> struct S { typename T::template x<long> m; };
#else
template <class T> struct S { typename T::template x<int> m; };
#endif
