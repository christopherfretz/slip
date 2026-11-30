#include "side.h"
// §4.3 TypeView `SubstTemplateTypeParmPack`: kept substituted pack against plain int.
template <class X, class Y> struct Pair {};
#ifdef B
template <class... Ts> struct S { template <class... Us> void f(Pair<int, Us>...); };
template struct S<int, long>;
#else
template <class... Ts> struct S { template <class... Us> void f(Pair<Ts, Us>...); };
template struct S<int, long>;
#endif
