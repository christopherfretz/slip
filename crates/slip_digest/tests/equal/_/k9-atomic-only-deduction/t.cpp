#include "side.h"
// WP-106 fix round 5 (MF-1): `_Atomic` alone is not an address space, so
// the K9 refusal leaves this TU determinate. Kiln agrees with clang on
// deduction from an `_Atomic` lvalue (re-check e's o2 and o4): `auto`
// and a template parameter both deduce `_Atomic int` from `ga` and from
// `cga`, and the overload choice follows (`pick<_Atomic int>`). Side B
// writes the types side A deduces; the calls are the same on both sides.
_Atomic int ga;
const _Atomic int cga = 0;
template <class T> struct S {};
template <class T> S<T> wrap(T);
template <class T> char pick(T);
short pick(...);
#ifdef B
_Atomic int a1 = ga;
_Atomic(int) a2 = cga;
S<_Atomic int> s1 = wrap(ga);
S<_Atomic(int)> s2 = wrap(cga);
#else
auto a1 = ga;
auto a2 = cga;
auto s1 = wrap(ga);
auto s2 = wrap(cga);
#endif
_BitInt(8 + sizeof(pick(ga))) v;
#ifdef PROOF
static_assert(__is_same(decltype(a1), _Atomic int));
static_assert(__is_same(decltype(a2), _Atomic int));
static_assert(__is_same(decltype(s1), S<_Atomic int>));
static_assert(__is_same(decltype(s2), S<_Atomic int>));
static_assert(__is_same(decltype(v), _BitInt(9)));
#endif
