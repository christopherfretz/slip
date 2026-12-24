#include "side.h"
// digest §4.3, digest-kinds §6 "Placed classes": `struct Q *p` declares the
// local class Q in f's block ([basic.scope.pdecl]/7), and that statement
// holds it: f is digested, and equal where the program is the same.
int f() { struct Q *p = nullptr; return p ? 1 : 0; }
