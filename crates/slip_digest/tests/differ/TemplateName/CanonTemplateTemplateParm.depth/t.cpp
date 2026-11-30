#include "side.h"
// §4.6 TemplateName `CanonTemplateTemplateParm.depth`: depth 0 against depth 1.
#ifdef B
template <template <class> class P> struct O { template <template <class> class Q, class T> struct S { Q<T> m; }; };
#else
template <template <class> class P> struct O { template <template <class> class Q, class T> struct S { P<T> m; }; };
#endif
