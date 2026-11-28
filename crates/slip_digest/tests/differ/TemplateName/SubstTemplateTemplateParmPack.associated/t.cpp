#include "side.h"
// §4.6 TemplateName `SubstTemplateTemplateParmPack.associated`: isolated Outer against Inner in Outer<A, K>::Inner<A, K>::f.
template <class T> struct A {}; template <class T> struct K {};
#ifdef B
template <template <class> class... Ps> struct Outer { template <template <class> class... Qs> struct Inner { template <class... Ds> void f(Qs<Ds>...); }; };
template struct Outer<A, K>::Inner<A, K>;
#else
template <template <class> class... Ps> struct Outer { template <template <class> class... Qs> struct Inner { template <class... Ds> void f(Ps<Ds>...); }; };
template struct Outer<A, K>::Inner<A, K>;
#endif
