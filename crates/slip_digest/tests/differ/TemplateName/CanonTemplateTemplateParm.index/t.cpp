#include "side.h"
// §4.6 TemplateName `CanonTemplateTemplateParm.index`: index 0 against index 1.
#ifdef B
template <template <class> class P, template <class> class Q, class T> struct S { Q<T> m; };
#else
template <template <class> class P, template <class> class Q, class T> struct S { P<T> m; };
#endif
