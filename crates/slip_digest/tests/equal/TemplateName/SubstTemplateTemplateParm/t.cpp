#include "side.h"
// §4.6 TemplateName `SubstTemplateTemplateParm`: sugar.
template <class T> struct A {}; template <template <class> class P> struct W { using R = P<int>; }; W<A> keep;
#ifdef B
A<int> v;
#else
W<A>::R v;
#endif
