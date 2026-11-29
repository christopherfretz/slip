char g(long);
#ifdef B
long long g(int);
#endif
struct S { int m = (
#include "t.inc"
//@file t.inc
1); } __attribute__((aligned(sizeof(g(1)))));
