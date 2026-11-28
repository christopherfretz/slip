#include "side.h"
// §4.6 TemplateName `SubstTemplateTemplateParmPack.index`: index 0 against index 1.
template <class T> struct A {}; template <class T> struct K {};
#ifdef B
template <template <class> class... As, template <class> class... Bs> void f(void(*)(As<int>...), void(*)(Bs<int>...)) { auto g = []<class... Cs>(Bs<Cs>...) {}; }
template void f(void(*)(A<int>, K<int>), void(*)(A<int>, K<int>));
#else
template <template <class> class... As, template <class> class... Bs> void f(void(*)(As<int>...), void(*)(Bs<int>...)) { auto g = []<class... Cs>(As<Cs>...) {}; }
template void f(void(*)(A<int>, K<int>), void(*)(A<int>, K<int>));
#endif
