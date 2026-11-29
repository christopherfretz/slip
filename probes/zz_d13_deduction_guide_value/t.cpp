#include "side.h"
template <class T> struct G { G(int); };
#ifdef B
G(int) -> G<_BitInt(8 + __is_same(__typeof_unqual__(_Atomic int), int))>;
#else
G(int) -> G<_BitInt(8)>;
#endif
