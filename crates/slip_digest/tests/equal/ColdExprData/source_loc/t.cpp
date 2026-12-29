#include "side.h"
// §7.4 ColdExprData: the values of `SourceLocValues` (expr_misc.rs). The
// value of a variable of static storage would hold the number
// (differ/_/static-value-source-loc).
#ifdef B

int f() { int v = __builtin_LINE(); return v; }
#else
int f() { int v = __builtin_LINE(); return v; }
#endif
