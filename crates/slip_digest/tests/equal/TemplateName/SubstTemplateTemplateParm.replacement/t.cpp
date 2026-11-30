#include "side.h"
// §4.6 TemplateName `SubstTemplateTemplateParm.replacement`: sugar.
namespace n { template <class T> struct A {}; } using n::A; template <template <class> class P> struct W { using R = P<int>; };
#ifdef B
W<A>::R v;
#else
W<n::A>::R v;
#endif
