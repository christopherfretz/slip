#include "side.h"
// §4.3 TypeView `TemplateSpecialization.args`.
template <class T, class U> struct A {};
#ifdef B
template <class T> struct S { A<T, long> m; };
#else
template <class T> struct S { A<T, int> m; };
#endif
