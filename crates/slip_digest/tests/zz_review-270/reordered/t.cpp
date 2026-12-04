#include "side.h"
#ifdef B
#pragma comment(lib, "pthread")
#pragma comment(lib, "m")
#else
#pragma comment(lib, "m")
#pragma comment(lib, "pthread")
#endif
int f() { return 1; }
