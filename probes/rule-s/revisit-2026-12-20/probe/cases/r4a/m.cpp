namespace lib { int foo(int,int); int bar(int,int);
template <class... T> int each(int a) {
  int r = [](int a, int b) { return foo(a, b); }(1, 2);
  r +=
#include "frag.inc"
  ;
  return r + a;
}
}
int ua() { return lib::each<int, long>(1); }
