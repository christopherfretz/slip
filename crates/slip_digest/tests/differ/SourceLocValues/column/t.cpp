#include "side.h"
// §7 SourceLocValues: `column`: the position differs, and with it the value of the variable.
#ifdef B
unsigned v =   __builtin_COLUMN();
#else
unsigned v = __builtin_COLUMN();
#endif
