#include "side.h"
// spec/digest.md §1 rule 5, §2.1 (WP-130): `using Base::operator=;` with `Base& operator=(const Base&)`. Adding a copy-assignment use on side B adds only u; no unit of D, its using-shadow, or Base changes (Kiln WP-3146 `690711450` declares D's implicit copy/move assignment at `}`).
struct Base { Base& operator=(const Base&); };
struct D : Base { using Base::operator=; };
#ifdef B
void u() { D d; d = d; }
#endif
