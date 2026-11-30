#include "side.h"
// §4.6 TemplateName `TemplateTemplateParm`: rename is sugar.
#ifdef B
template <template <class> class Q, class T> struct S { Q<T> m; };
#else
template <template <class> class P, class T> struct S { P<T> m; };
#endif
