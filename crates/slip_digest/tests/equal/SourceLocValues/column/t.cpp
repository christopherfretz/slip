#include "side.h"
// §7 SourceLocValues: `column`: only the position differs. The value of a
// variable of static storage would hold it (differ/_/static-value-source-column).
#ifdef B
unsigned f() { unsigned v =   __builtin_COLUMN(); return v; }
#else
unsigned f() { unsigned v = __builtin_COLUMN(); return v; }
#endif
