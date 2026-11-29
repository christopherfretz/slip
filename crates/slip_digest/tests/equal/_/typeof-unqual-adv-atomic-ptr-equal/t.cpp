#include "side.h"
// WP-106 FR2 adversarial sweep (Axis 5 negative control):
// Pointer-to-_Atomic(int) and pointer-to-address_space(1)-int have NO top-level
// _Atomic/address_space qualifier on the pointer itself -> typeof_unqual stays
// equal and determinate!
#ifdef B
_Atomic(int) *v1;
__attribute__((address_space(1))) int *v2;
#else
__typeof_unqual__(_Atomic(int) *) v1;
__typeof_unqual__(__attribute__((address_space(1))) int *) v2;
#endif
