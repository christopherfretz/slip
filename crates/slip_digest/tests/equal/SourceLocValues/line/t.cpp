#include "side.h"
// §7 SourceLocValues: `line`: only the position differs. The value of a
// variable of static storage would hold it (differ/_/static-value-source-line).
#ifdef B
#line 20
unsigned f() { unsigned v = __builtin_LINE(); return v; }
#else
#line 10
unsigned f() { unsigned v = __builtin_LINE(); return v; }
#endif
