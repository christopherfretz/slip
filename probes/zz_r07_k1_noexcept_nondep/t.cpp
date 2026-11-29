#include "side.h"
#ifdef B
void nx() noexcept(__is_same(__typeof_unqual__(_Atomic int), int));
#else
void nx() noexcept(__is_same(_Atomic int, int));
#endif
