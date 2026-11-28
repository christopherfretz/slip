#include "side.h"
// §4.3 TypeView `SubstTemplateTypeParmPack.associated`: isolated Outer against Outer::g in Outer<int, long>::g<int, long>().
template <class X, class Y> struct Pair {};
#ifdef B
template <class... As> struct Outer { template <class... Cs> void g() { auto lam = []<class... Ds>(Pair<Cs, Ds>...) {}; } };
template void Outer<int, long>::g<int, long>();
#else
template <class... As> struct Outer { template <class... Cs> void g() { auto lam = []<class... Ds>(Pair<As, Ds>...) {}; } };
template void Outer<int, long>::g<int, long>();
#endif
