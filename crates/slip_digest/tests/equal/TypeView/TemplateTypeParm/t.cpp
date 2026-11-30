#include "side.h"
// §4.3 TypeView `TemplateTypeParm`: parameter rename is sugar.
#ifdef B
template <class U> struct S { U m; };
#else
template <class T> struct S { T m; };
#endif
