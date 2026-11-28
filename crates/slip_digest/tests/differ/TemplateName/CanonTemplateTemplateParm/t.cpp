#include "side.h"
// §4.6 TemplateName `CanonTemplateTemplateParm`.
template <class T> struct A {};
#ifdef B
template <template <class> class P, class T> struct S { A<T> m; };
#else
template <template <class> class P, class T> struct S { P<T> m; };
#endif
