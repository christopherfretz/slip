#include "side.h"
// §4.3 TypeView `CanonTemplateTypeParm.index`: index 0 against index 1.
#ifdef B
template <class T, class U> struct S { U m; };
#else
template <class T, class U> struct S { T m; };
#endif
