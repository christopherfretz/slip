#include "side.h"
// §4.6 TemplateName `TemplateTemplateParm.pack`: sugar copy of pack.
template <template <class> class... X> struct O {};
#ifdef B
template <template <class> class... Qs> struct S { O<Qs...> m; };
#else
template <template <class> class... Ps> struct S { O<Ps...> m; };
#endif
