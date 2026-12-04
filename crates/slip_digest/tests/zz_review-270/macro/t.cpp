#include "side.h"
#define LINK(x) _Pragma("comment(lib, \"m\")")
#ifndef B
LINK(m)
#endif
int f() { return 1; }
