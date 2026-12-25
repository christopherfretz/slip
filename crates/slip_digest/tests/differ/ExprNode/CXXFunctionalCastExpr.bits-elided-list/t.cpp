#include "side.h"
// §7 ExprNode `CXXFunctionalCastExpr.bits-elided-list` (WP-802): `C{y}` whose element is the object itself, and `C(y)`.
struct C { C(int); C(const C &); int x; };
#ifdef B
int v = C(C{1}).x;
#else
int v = C{C{1}}.x;
#endif
