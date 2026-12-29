#include "side.h"
// §7 SourceLocValues: `file_name`: only the position differs. The value of a
// variable of static storage would hold it (differ/_/static-value-source-file-name).
#ifdef B
#line 10 "b.cpp"
const char *f() { const char *v = __builtin_FILE_NAME(); return v; }
#else
#line 10 "a.cpp"
const char *f() { const char *v = __builtin_FILE_NAME(); return v; }
#endif
