#include "side.h"
// §4.3 TypeView `CanonTemplateTypeParm`.
#ifdef B
template <class T> struct S { int m; };
#else
template <class T> struct S { T m; };
#endif
