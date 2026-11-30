#include "side.h"
// §4.3 TypeView `DependentTemplateSpecialization.keyword`: typename against struct.
#ifdef B
template <class T> struct S { struct T::template x<int> m; };
#else
template <class T> struct S { typename T::template x<int> m; };
#endif
