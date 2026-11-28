#include "side.h"
// §4.6 TemplateName `CanonTemplateTemplateParm.pack`: non-pack against pack inside same PackExpansion.
#ifdef B
template <class... Us> struct O { template <template <class> class... P> struct S { void (*m)(P<Us>...); }; };
#else
template <class... Us> struct O { template <template <class> class P> struct S { void (*m)(P<Us>...); }; };
#endif
