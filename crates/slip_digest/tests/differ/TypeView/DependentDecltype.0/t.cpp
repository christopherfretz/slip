#include "side.h"
// §4.3 TypeView `DependentDecltype.0`.
#ifdef B
template <class T> struct S { decltype(T() + 1) m; };
#else
template <class T> struct S { decltype(T()) m; };
#endif
