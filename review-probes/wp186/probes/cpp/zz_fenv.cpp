#include <cfenv>
#include <cstdio>
#pragma STDC FENV_ACCESS ON
__attribute__((noinline)) bool f() { return 1.0 / 3.0 == 0.3333333333333333; }
int main() { std::fesetround(FE_UPWARD); std::printf("fenv_access f()=%d\n", f()); }
