#include "side.h"
// §4.6 TemplateName `SubstTemplateTemplateParm.associated`: sugar.
template <class T> struct A {}; template <template <class> class P> struct W1 { using R = P<int>; }; template <template <class> class P> struct W2 { using R = P<int>; }; W1<A> k1; W2<A> k2;
#ifdef B
W2<A>::R v;
#else
W1<A>::R v;
#endif
