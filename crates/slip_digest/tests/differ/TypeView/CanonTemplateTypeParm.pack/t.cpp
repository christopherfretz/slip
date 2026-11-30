#include "side.h"
// §4.3 TypeView `CanonTemplateTypeParm.pack`: non-pack against pack inside same PackExpansion.
template <class X, class Y> struct Pair {};
#ifdef B
template <class... Us> struct O { template <class... T> struct S { void (*m)(Pair<T, Us>...); }; };
#else
template <class... Us> struct O { template <class T> struct S { void (*m)(Pair<T, Us>...); }; };
#endif
