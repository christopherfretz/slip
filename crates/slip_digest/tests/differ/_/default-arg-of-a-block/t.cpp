#include "side.h"
// WP-727, §7 "Shared nodes": the call takes the default argument of the block's declaration or of the namespace's. The callee is one function.
int f(int x = 1);
#ifdef B
int g() { int f(int x = 2); return ::f(); }
#else
int g() { int f(int x = 2); return f(); }
#endif
