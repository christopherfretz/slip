#define NAME s1
#include "h.inc"
#undef NAME
#define NAME s2
#include "h.inc"
#undef NAME
int u = s1(1, 2) + s2(1, 2, 3);
