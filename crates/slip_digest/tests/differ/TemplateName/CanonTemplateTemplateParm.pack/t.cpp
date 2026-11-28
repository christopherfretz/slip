#include "side.h"
// §4.6 TemplateName `CanonTemplateTemplateParm.pack`: non-pack against pack.
#ifdef B
template <template <class> class... P> struct S { template <class... Ts> void f(P<Ts>...); };
#else
template <template <class> class P> struct S { template <class... Ts> void f(P<Ts>...); };
#endif
