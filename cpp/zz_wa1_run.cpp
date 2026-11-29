#include <cstdio>
const int m5 = __builtin_is_constant_evaluated() ? 1 : 2;
int f6() { const int m6 = __builtin_is_constant_evaluated() ? 1 : 2; return m6; }
int main() { printf("m5=%d m6=%d\n", m5, f6()); }
