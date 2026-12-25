// std: c++26
#include "side.h"
// digest §4.3 "Names a program reads": a local variable.
template <auto V> int q = 0;
#ifdef B
int f() { static int y; return q<^^y> + y; }
#else
int f() { static int x; return q<^^x> + x; }
#endif
