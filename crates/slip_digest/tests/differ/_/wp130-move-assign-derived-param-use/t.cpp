#include "side.h"
// spec/digest.md §1 rule 5, §2.1 (WP-130): `using Base::operator=;` where Base::operator=(D&&) is hidden by D's implicit move assignment (Kiln WP-3146 `690711450`). Adding a move-assignment use on side B adds only u; no unit of D, its using-shadow, or Base changes.
struct D;
struct Base { Base& operator=(D&&); };
struct D : Base { using Base::operator=; };
#ifdef B
void u(D& a, D& b) { a = static_cast<D&&>(b); }
#endif
