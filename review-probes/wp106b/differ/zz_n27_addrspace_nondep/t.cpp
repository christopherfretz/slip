#include "side.h"
#ifdef B
__typeof_unqual__(__attribute__((address_space(1))) int) *v;
#else
__attribute__((address_space(1))) int *v;
#endif
