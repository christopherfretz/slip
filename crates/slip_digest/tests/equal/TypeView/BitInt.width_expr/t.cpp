#include "side.h"
// §4.3 TypeView `BitInt.width_expr` (Kiln WP-3784): the width as written is
// sugar; `width` is the fact.
#ifdef B
_BitInt(4 + 4) v;
#else
_BitInt(8) v;
#endif
