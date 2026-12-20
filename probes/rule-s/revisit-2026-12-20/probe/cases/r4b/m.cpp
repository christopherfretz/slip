namespace lib { int foo(int,int); int bar(int,int);
template <class U> int each(U u) {
  int r = [](int a, int b) { return foo(a, b); }(1, 2);
#include "frag.inc"
  return r;
}
}
int ua() { return lib::each(1); }
