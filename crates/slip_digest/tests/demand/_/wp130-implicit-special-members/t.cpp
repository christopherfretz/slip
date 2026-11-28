#include "side.h"
// spec/digest.md §1 rule 5, §2.2 (WP-130 item 3): on a non-polymorphic class, using every implicit special member (default ctor, copy ctor, move ctor, copy assign, move assign, dtor) on side B changes neither C nor its declared group sum; each implicit special member appears only as a derived unit on demand.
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
