#include "side.h"
// §4.3 TypeView `TemplateSpecialization`.
template <class T> struct A {};
#ifdef B
template <class T> struct S { T m; };
#else
template <class T> struct S { A<T> m; };
#endif
