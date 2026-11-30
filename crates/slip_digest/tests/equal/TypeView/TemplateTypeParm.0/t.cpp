#include "side.h"
// §4.3 TypeView `TemplateTypeParm.0`: parameter decl is sugar.
#ifdef B
template <class U> void f(U);
#else
template <class T> void f(T);
#endif
