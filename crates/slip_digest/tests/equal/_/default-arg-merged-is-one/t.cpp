#include "side.h"
// WP-727: a later declaration in the same scope holds the default argument of the earlier one and is no second one.
int f(int x = 1);
#ifdef B
int f(int x);
#endif
int f(int y) { return y; }
int g() { return f(); }
