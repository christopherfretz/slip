#include "a.h"
int rep(const char *, int x) { return x; }
#define ONE(x) rep(#x, x)
template <class HE> int hw(llvm::S s) { return s.p[0]; }
template <class T> struct P {
  int run() { return ONE(hw<int>(llvm::S("123"))); }
};
int use() { return P<int>().run(); }
