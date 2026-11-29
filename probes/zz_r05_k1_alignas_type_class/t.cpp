#include "side.h"
struct P { char a[3]; };
#ifdef B
struct alignas(__typeof_unqual__(_Atomic P)) SA { char c; };
#else
struct alignas(_Atomic P) SA { char c; };
#endif
