#include "side.h"
void h(const _Atomic int *);
#ifdef B
void h(const __typeof_unqual__(_Atomic int) *);
#else
void h(const _Atomic int *);
#endif
void h(const _Atomic int *) {}
