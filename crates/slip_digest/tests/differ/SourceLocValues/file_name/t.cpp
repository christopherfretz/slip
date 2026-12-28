#include "side.h"
// §7 SourceLocValues: `file_name`: the position differs, and with it the value of the variable.
#ifdef B
#line 10 "b.cpp"
const char *v = __builtin_FILE_NAME();
#else
#line 10 "a.cpp"
const char *v = __builtin_FILE_NAME();
#endif
