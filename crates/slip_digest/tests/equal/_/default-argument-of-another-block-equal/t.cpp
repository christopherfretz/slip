#include "side.h"
// digest-kinds §7 `CXXDefaultArgExpr.a` (WP-622): the namespace's declaration or the block's own supplies the default, and both are equal (no C linkage).
int c(int = 5);
int g() {
  int c(int = 5);
#ifdef B
  return c();
#else
  return ::c();
#endif
}
