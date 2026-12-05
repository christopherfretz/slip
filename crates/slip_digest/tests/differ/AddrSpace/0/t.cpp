#include "side.h"
// §4.3 AddrSpace `0`: address space word 1 against 2.
#ifdef B
__attribute__((address_space(2))) int *v;
#else
__attribute__((address_space(1))) int *v;
#endif
