#include "side.h"
// digest-kinds §2.4 (WP-602): the block's using-declaration names another function, so `g` differs. The call takes 5 in both programs: a stated over-refusal.
int c(int = 5);
int e(int);
int g() {
  int c(int = 5);
  {
#ifdef B
    using ::e;
#else
    using ::c;
#endif
    return c();
  }
}
