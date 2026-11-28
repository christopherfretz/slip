#include "side.h"
// spec/digest.md §2.1 (WP-130, Kiln WP-3145 `690711450`): a written constructor hides an inherited constructor shadow in either declaration order, and the class's implicit copy constructor does not disturb either order.
struct Base { Base(int); Base(double); };
#ifdef B
struct D : Base { D(int); using Base::Base; };
#else
struct D : Base { using Base::Base; D(int); };
#endif
void u() { D d(1); D d2(1.0); D d3(d); }
