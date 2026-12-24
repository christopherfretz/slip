#include "side.h"
// WP-727: two declarations with the same default argument. It does not matter which one the call takes.
int f(int x = 1);
#ifdef B
int g() { int f(int x = 1); return ::f(); }
#else
int g() { int f(int x = 1); return f(); }
#endif
