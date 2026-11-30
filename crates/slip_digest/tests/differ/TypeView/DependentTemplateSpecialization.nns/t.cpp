#include "side.h"
// §4.3 TypeView `DependentTemplateSpecialization.nns`.
#ifdef B
template <class T, class U> struct S { typename U::template x<int> m; };
#else
template <class T, class U> struct S { typename T::template x<int> m; };
#endif
