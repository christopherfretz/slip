namespace lib {
int foo(int, int);
template <class U> int each(U u) {
  int r = [](int a, int b) { return foo(a, b); }(1, 2);
#include "tail.inc"
}
int ua() { return lib::each<int>(1); }
