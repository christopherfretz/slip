#include <cstdio>
__attribute__((noinline)) bool f() {
#pragma STDC FENV_ROUND FE_UPWARD
  return 1.0 / 3.0 == 0.3333333333333333;
}
int main() { std::printf("fenv_round f()=%d\n", f()); }
