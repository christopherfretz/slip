#include "side.h"
// spec/digest.md §1 rule 5, §2.1 (WP-130): inheriting constructor `using Base::Base;` with and without `D d(1);` and a copy `D d2(d);`. Adding u on side B adds only u; no unit of D, its constructor using-shadows, or Base changes.
struct Base { Base(int); };
struct D : Base { using Base::Base; };
#ifdef B
void u() { D d(1); D d2(d); }
#endif
