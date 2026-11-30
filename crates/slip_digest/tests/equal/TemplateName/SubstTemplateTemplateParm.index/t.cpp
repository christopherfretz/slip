#include "side.h"
// §4.6 TemplateName `SubstTemplateTemplateParm.index`: sugar.
template <class T> struct A {}; template <template <class> class P, template <class> class Q> struct W { using R1 = P<int>; using R2 = Q<int>; };
#ifdef B
W<A, A>::R2 v;
#else
W<A, A>::R1 v;
#endif
