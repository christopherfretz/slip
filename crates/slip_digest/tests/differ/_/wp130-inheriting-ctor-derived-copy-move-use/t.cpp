#include "side.h"
// spec/digest.md §1 rule 5, §2.1 (WP-130): inheriting constructor `using Base::Base;` where Base also declares `Base(const D&)` and `Base(D&&)` (hidden by D's implicit copy and move constructors, declared eagerly at `}` by Kiln WP-3146 `690711450`). Adding u on side B adds only u; no unit of D, its shadows, or Base changes.
struct D;
struct Base { Base(int); Base(const D&); Base(D&&); };
struct D : Base { using Base::Base; };
#ifdef B
void u() { D d(1); D d2(d); D d3(static_cast<D&&>(d)); }
#endif
