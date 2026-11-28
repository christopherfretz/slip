#include "side.h"
// spec/digest.md §1 rule 5, §2.2 (WP-130 item 3): implicit special members (default ctor, copy ctor, move ctor, copy assign, move assign, dtor) are derived units only when referenced or defined; using them on side B adds only u among declared units and changes neither C nor its listed members.
struct M { ~M(); };
struct C { int x; M m; };
#ifdef B
void u() {
  C a;
  C b(a);
  b = a;
  C c(static_cast<C&&>(b));
  c = static_cast<C&&>(a);
}
#endif
