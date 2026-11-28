#include "side.h"
// spec/digest.md §2.1 (WP-130, Kiln WP-3145 `690711450`): a written copy assignment hides Base::operator=(const D&) and suppresses the implicit move assignment in either declaration order, leaving Base::operator=(D&&) visible in both.
struct D;
struct Base { Base& operator=(const D&); Base& operator=(D&&); };
#ifdef B
struct D : Base { D& operator=(const D&); using Base::operator=; };
#else
struct D : Base { using Base::operator=; D& operator=(const D&); };
#endif
