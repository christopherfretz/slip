#include "side.h"
template <class T, int N> using DropT = _BitInt(N);
#ifdef B
DropT<const __typeof_unqual__(_Atomic int), 8 + __is_same(__typeof_unqual__(_Atomic int), int)> v;
#else
DropT<const _Atomic int, 8> v;
#endif
#ifdef PROOF
#ifdef B
static_assert(__is_same(decltype(v), _BitInt(9)));
#else
static_assert(__is_same(decltype(v), _BitInt(8)));
#endif
#endif
