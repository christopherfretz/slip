#include "side.h"
// digest §4.3, digest-kinds §6 "Placed classes": `struct Q *p` declares the
// local class Q in f's block ([basic.scope.pdecl]/7), and that statement
// holds it. With a Q of the namespace in front, the same text names that one.
#ifdef B
struct Q;
#endif
int f() { struct Q *p = nullptr; return p ? 1 : 0; }
#ifndef B
struct Q;
#endif
