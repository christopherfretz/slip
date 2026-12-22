int f(int a) {
#if 1
  a = 1;
#else
  a = 2;
#endif
  if (a) {
#include "t.inc"
  }
  return a;
}
int g(int a) { return a; }
