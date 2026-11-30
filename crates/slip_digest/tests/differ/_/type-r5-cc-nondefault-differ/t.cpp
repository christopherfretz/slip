#include "side.h"
// WP-106 item 1 (§4.2 rule 5): ms_abi differs from default.
#ifdef B
void (*v)();
#else
void (__attribute__((ms_abi)) *v)();
#endif
