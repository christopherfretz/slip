#include "side.h"
// spec/digest.md §1 rule 5, §2.1 (WP-130): `using Base::operator=;` with `Base& operator=(Base&&)`. Adding a move-assignment use on side B adds only u; no unit of D, its using-shadow, or Base changes (Kiln WP-3146 `690711450`).
struct Base { Base& operator=(Base&&); };
struct D : Base { using Base::operator=; };
#ifdef B
void u() { D a, b; a = static_cast<D&&>(b); }
#endif
