#include "side.h"
// WP-106 item 1 (§4.2 rule 5): sysv_abi is default on x86-64 Linux -> equal.
#ifdef B
void (*v)();
#else
void (__attribute__((sysv_abi)) *v)();
#endif
