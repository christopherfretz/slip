#include "side.h"
// §4.3 BuiltinType `BuiltinFn`: builtin function callee against normal function.
long g(long, long);
#ifdef B
long f(long x) { return g(x, 1); }
#else
long f(long x) { return __builtin_expect(x, 1); }
#endif
