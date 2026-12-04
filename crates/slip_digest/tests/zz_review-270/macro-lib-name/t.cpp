#include "side.h"
#ifdef B
#define LIB "pthread"
#else
#define LIB "m"
#endif
#pragma comment(lib, LIB)
int f() { return 1; }
