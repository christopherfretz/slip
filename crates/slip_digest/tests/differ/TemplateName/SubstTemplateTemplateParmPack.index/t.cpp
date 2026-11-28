#include "side.h"
// §4.6 TemplateName `SubstTemplateTemplateParmPack.index`: index 0 against index 1.
template <class T> struct A {}; template <class T> struct K {}; template <template <class> class... Ts> struct L {}; template <class X, class Y> struct H;
#ifdef B
template <template <class> class... As, template <class> class... Bs> struct H<L<As...>, L<Bs...>> { template <class... Cs> void f(Bs<Cs>...); };
template struct H<L<A, K>, L<A, K>>;
#else
template <template <class> class... As, template <class> class... Bs> struct H<L<As...>, L<Bs...>> { template <class... Cs> void f(As<Cs>...); };
template struct H<L<A, K>, L<A, K>>;
#endif
