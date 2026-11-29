#include "side.h"
struct P { char a[3]; };
#ifdef B
struct SM { alignas(__typeof_unqual__(_Atomic P)) char c; char d; };
#else
struct SM { alignas(_Atomic P) char c; char d; };
#endif
