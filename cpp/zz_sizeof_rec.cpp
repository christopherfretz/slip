#include <stdio.h>
struct S { int a; int b; };
struct W { long a; char c; };
struct SBF { int a : 3; int b : 30; };
typedef int V4 __attribute__((vector_size(16)));
static_assert(sizeof(S) == 8 && alignof(W) == 8 && sizeof(SBF) == 8 && sizeof(V4) == 16 && sizeof(_BitInt(8)) == 1 && sizeof(_BitInt(8)[3]) == 3);
int f() { if (sizeof(S) == 8) return 1; return 2; }
int main() { printf("%d\n", f()); }
