#include "side.h"
// WP-106 fix round 3 (G): the pair `equal/TypeOfOperand/Expr.0` had before
// WP-156 gave each `__typeof__` an operand unit naming its entity.
int a, b;
#ifdef B
__typeof__(b) v;
#else
__typeof__(a) v;
#endif
