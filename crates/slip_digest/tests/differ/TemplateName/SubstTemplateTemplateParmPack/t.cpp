#include "side.h"
// §4.6 TemplateName `SubstTemplateTemplateParmPack`.
template <class T> struct A {}; template <class T> struct K {};
#ifdef B
template <template <class> class... Ps> struct S { template <class... Us> void f(A<Us>...); };
template struct S<A, K>;
#else
template <template <class> class... Ps> struct S { template <class... Us> void f(Ps<Us>...); };
template struct S<A, K>;
#endif
