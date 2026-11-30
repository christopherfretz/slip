#include "side.h"
// §4.3 TypeView `DependentDecltype`.
#ifdef B
template <class T> struct S { T m; };
#else
template <class T> struct S { decltype(T()) m; };
#endif
