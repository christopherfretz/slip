char g(long);
#ifdef B
long long g(int);
#endif
struct S { int m = (
#include "t.inc"
static_assert(alignof(S) == SZ);
