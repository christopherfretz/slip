#include "side.h"
// §4.6 TemplateName `TemplateTemplateParm.depth`: sugar copy of depth.
#ifdef B
template <template <class> class Q> struct O { template <class T> struct S { Q<T> m; }; };
#else
template <template <class> class P> struct O { template <class T> struct S { P<T> m; }; };
#endif
