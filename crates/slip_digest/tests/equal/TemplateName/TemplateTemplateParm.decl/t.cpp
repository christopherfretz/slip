#include "side.h"
// §4.6 TemplateName `TemplateTemplateParm.decl`: parameter decl is sugar.
template <template <class> class X> struct O {};
#ifdef B
template <template <class> class Q> struct S { O<Q> m; };
#else
template <template <class> class P> struct S { O<P> m; };
#endif
