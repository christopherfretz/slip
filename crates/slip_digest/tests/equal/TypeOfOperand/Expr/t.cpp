#include "side.h"
// §4.3 TypeOfOperand `Expr`: non-dependent typeof(expr) is sugar. The operand
// names no entity, so no operand unit (WP-156) tells the sides apart; the
// pair with a named operand is `differ/_/typeof-operand-expr-names-entity` (WP-106 FR3, G).
#ifdef B
int v;
#else
__typeof__(0) v;
#endif
