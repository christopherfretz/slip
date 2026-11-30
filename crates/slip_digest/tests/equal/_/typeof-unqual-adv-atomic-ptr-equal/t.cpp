#include "side.h"
// WP-106 FR2 adversarial sweep (Axis 5 negative control):
// Pointer-to-_Atomic(int) and pointer-to-address_space(1)-int have NO top-level
// _Atomic/address_space qualifier on the pointer itself -> typeof_unqual stays
// equal and determinate!
// Fix round 5 (MF-1): the address-space half (`v2`) is gone, since an
// address space anywhere refuses the whole TU for Kiln K9.
#ifdef B
_Atomic(int) *v1;
#else
__typeof_unqual__(_Atomic(int) *) v1;
#endif
