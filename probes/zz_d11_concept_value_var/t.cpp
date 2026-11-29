#include "side.h"
template <class T> concept C = __is_same(T, const int);
#ifdef B
constexpr bool cb = C<const __typeof_unqual__(_Atomic int)>;
#else
constexpr bool cb = C<const _Atomic int>;
#endif
#ifdef PROOF
#ifdef B
static_assert(cb);
#else
static_assert(!cb);
#endif
#endif
