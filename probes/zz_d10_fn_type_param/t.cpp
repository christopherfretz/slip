#include "side.h"
#ifdef B
void (*fp)(const __typeof_unqual__(_Atomic int));
#else
void (*fp)(_Atomic int);
#endif
#ifdef PROOF
#ifdef B
static_assert(__is_same(decltype(fp), void (*)(int)));
#else
static_assert(__is_same(decltype(fp), void (*)(_Atomic int)));
#endif
#endif
