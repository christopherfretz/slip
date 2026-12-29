#include "side.h"
// §7 SourceLocValues: `line`: the position differs, and with it the value of the variable.
#ifdef B
#line 20
unsigned v = __builtin_LINE();
#else
#line 10
unsigned v = __builtin_LINE();
#endif
