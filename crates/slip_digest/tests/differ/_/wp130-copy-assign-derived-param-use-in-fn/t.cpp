#include "side.h"
// spec/digest.md §1 rule 5, §2.1 (WP-130): `using Base::operator=;` where Base::operator=(const D&) is hidden by D's implicit copy assignment (Kiln WP-3146 `690711450`). Adding the assignment inside an existing function u changes only u; neither D, its using-shadow, nor Base changes.
struct D;
struct Base { Base& operator=(const D&); };
struct D : Base { using Base::operator=; };
void u(D& a, const D& b) {
#ifdef B
  a = b;
#endif
}
