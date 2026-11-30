#include "side.h"
// §4.3 TypeOfOperand `Expr.0`: two expressions of same type in typeof, naming
// no entity; the pair naming `a` and `b` is `differ/_/typeof-operand-expr-two-entities`
// (WP-106 FR3, G).
#ifdef B
__typeof__(1) v;
#else
__typeof__(0) v;
#endif
