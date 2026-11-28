#include "side.h"
// §4.3 TypeView `CanonTemplateTypeParm.pack`: non-pack against pack.
#ifdef B
template <class... T> struct S { void f(T...); };
#else
template <class T> struct S { void f(T); };
#endif
