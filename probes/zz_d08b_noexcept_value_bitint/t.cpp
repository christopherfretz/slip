#include "side.h"
int h(int) noexcept;
template <class T> int h(T);
#ifdef B
_BitInt(8 + noexcept(h(static_cast<__typeof_unqual__(_Atomic int)>(0)))) v;
#else
_BitInt(8 + noexcept(h(static_cast<_Atomic int>(0)))) v;
#endif
#ifdef PROOF
#ifdef B
static_assert(__is_same(decltype(v), _BitInt(9)));
#else
static_assert(__is_same(decltype(v), _BitInt(8)));
#endif
#endif
