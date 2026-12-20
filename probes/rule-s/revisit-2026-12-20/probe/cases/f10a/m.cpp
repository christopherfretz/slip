namespace lib {
int foo(int, int);
template <class... T> int each(int a) {
  int r = [](int a, int b) { return foo(a, b); }(1, 2);
#include "tail.inc"
}
int ua() { return lib::each<int, long>(1); }
