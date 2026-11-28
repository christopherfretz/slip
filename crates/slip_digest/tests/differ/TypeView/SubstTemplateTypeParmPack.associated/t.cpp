#include "side.h"
// §4.3 TypeView `SubstTemplateTypeParmPack.associated`: S1 against S2.
template <class X, class Y> struct Pair {};
template <class... Ts> struct S1 { template <class... Us> void f(Pair<Ts, Us>...); };
template <class... Ts> struct S2 { template <class... Us> void f(Pair<Ts, Us>...); };
#ifdef B
template struct S2<int, long>;
#else
template struct S1<int, long>;
#endif
