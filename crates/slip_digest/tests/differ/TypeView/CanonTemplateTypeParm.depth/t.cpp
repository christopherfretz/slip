#include "side.h"
// §4.3 TypeView `CanonTemplateTypeParm.depth`: depth 0 against depth 1.
#ifdef B
template <class T> struct O { template <class U> struct S { U m; }; };
#else
template <class T> struct O { template <class U> struct S { T m; }; };
#endif
