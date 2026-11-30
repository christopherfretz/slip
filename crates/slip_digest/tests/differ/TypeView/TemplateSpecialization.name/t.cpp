#include "side.h"
// §4.3 TypeView `TemplateSpecialization.name`.
template <class T> struct A {}; template <class T> struct K {};
#ifdef B
template <class T> struct S { K<T> m; };
#else
template <class T> struct S { A<T> m; };
#endif
