#include "side.h"
template <class T> struct G { G(int); };
#ifdef B
G(int) -> G<_BitInt(8 + __is_same(__typeof_unqual__(_Atomic int), int))>;
#else
G(int) -> G<_BitInt(8)>;
#endif
G g(0);
#ifdef PROOF
#ifdef B
static_assert(__is_same(decltype(g), G<_BitInt(9)>));
#else
static_assert(__is_same(decltype(g), G<_BitInt(8)>));
#endif
#endif
