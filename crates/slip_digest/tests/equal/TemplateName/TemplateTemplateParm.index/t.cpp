#include "side.h"
// §4.6 TemplateName `TemplateTemplateParm.index`: sugar copy of index.
#ifdef B
template <class A, template <class> class Q> struct S { Q<A> m; };
#else
template <class A, template <class> class P> struct S { P<A> m; };
#endif
