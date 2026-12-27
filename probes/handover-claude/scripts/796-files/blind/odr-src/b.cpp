#include "b.h"
int b() { int (*volatile f)(int) = &neu::pick; return f(0); }
