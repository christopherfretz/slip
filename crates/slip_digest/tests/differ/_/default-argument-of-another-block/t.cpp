#include "side.h"
// digest-kinds §7 `CXXDefaultArgExpr.a` (WP-622): the namespace's declaration or the block's own supplies the default (no C linkage).
int c(int = 5);
int e(int);
int g() {
  int c(int = 7);
  {
#ifdef B
    using ::e;
#else
    using ::c;
#endif
    return c();
  }
}
