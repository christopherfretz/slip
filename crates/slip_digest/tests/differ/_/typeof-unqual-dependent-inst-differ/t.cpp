// std: c++20
#include "side.h"
// PR #61 FR1 (SF-3): dependent `__typeof_unqual__(T)` / `__typeof_unqual__(t)`
// vs `T` / `__typeof__(t)` in positions instantiated with `const int` (clang
// gives the two sides different values or types).
#ifdef B
template <class T> struct Q2 { static constexpr int n = __is_same(T, T); };
template <class T> struct BS2 { char m[8 + __is_same(T, int)]; };
template <class T> void h2() noexcept(__is_same(T, int)) {}
template <class T> struct E2 { static T t; static constexpr int n = __is_same(__typeof__(t), int); };
template <class T> struct R2 { using type = T[2]; };
#else
template <class T> struct Q2 { static constexpr int n = __is_same(__typeof_unqual__(T), T); };
template <class T> struct BS2 { char m[8 + __is_same(__typeof_unqual__(T), int)]; };
template <class T> void h2() noexcept(__is_same(__typeof_unqual__(T), int)) {}
template <class T> struct E2 { static T t; static constexpr int n = __is_same(__typeof_unqual__(t), int); };
template <class T> struct R2 { using type = __typeof_unqual__(T[2]); };
#endif
int z1 = Q2<const int>::n;
BS2<const int> z2;
void z3() { h2<const int>(); }
int z4 = E2<const int>::n;
R2<const int>::type *z5;
