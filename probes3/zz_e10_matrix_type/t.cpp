#include "side.h"
// args: -fenable-matrix
#ifdef B
typedef int M __attribute__((matrix_type(1 + __is_same(__typeof_unqual__(_Atomic int), int), 2)));
#else
typedef int M __attribute__((matrix_type(1, 2)));
#endif
#ifdef PROOF
#ifdef B
static_assert(sizeof(M) == 16);
#else
static_assert(sizeof(M) == 8);
#endif
#endif
