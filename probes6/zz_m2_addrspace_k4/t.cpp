#include "side.h"
// D2 probe: K1 over an address space only (no _Atomic in the TU), at a K4 position.
template <bool> struct X { int f(); };
template <> struct X<false>;
#ifdef B
template <> struct X<__is_same(__typeof_unqual__(__attribute__((address_space(1))) int), int)> { long f(); };
#else
template <> struct X<false> { long f(); };
#endif
#ifdef PROOF
#ifdef B
static_assert(__is_same(decltype(X<true>().f()), long));
#else
static_assert(__is_same(decltype(X<true>().f()), int));
static_assert(__is_same(decltype(X<false>().f()), long));
#endif
#endif
