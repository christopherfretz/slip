#include "side.h"
// §4.3 TypeView `SubstTemplateTypeParmPack.index`: index 0 against index 1 on same associated template.
template <class X, class Y> struct Pair {};
#ifdef B
template <class... As, class... Bs> void f(void(*)(As...), void(*)(Bs...)) { auto g = []<class... Cs>(Pair<Bs, Cs>...) {}; }
template void f(void(*)(int, long), void(*)(int, long));
#else
template <class... As, class... Bs> void f(void(*)(As...), void(*)(Bs...)) { auto g = []<class... Cs>(Pair<As, Cs>...) {}; }
template void f(void(*)(int, long), void(*)(int, long));
#endif
