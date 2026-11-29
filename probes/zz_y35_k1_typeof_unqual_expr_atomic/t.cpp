#include "side.h"
extern _Atomic int ai;
#ifdef B
__typeof_unqual__(ai) v;
#else
_Atomic int v;
#endif
