#include <cfenv>
#include <cstdio>
#pragma STDC FENV_ROUND FE_DYNAMIC
int f() { int r = 0; if (1.0 / 3.0 == 0.3333333333333333) r = 1; return r; }
int main() { std::fesetround(FE_UPWARD); int a = f(); std::fesetround(FE_TONEAREST); std::printf("f=%d\n", a); }
