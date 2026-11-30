#include "side.h"
// §4.6 TemplateName `SubstTemplateTemplateParmPack.args`: <A, K> against <A, C>.
template <class T> struct A {};
template <class T> struct K {};
template <class T> struct C {};
template <template <class> class... Ps> struct S1 { template <class... Us> void f(Ps<Us>...); };
template <template <class> class... Ps> struct S2 { template <class... Us> void f(Ps<Us>...); };
#ifdef B
template struct S1<A, C>;
#else
template struct S1<A, K>;
#endif
