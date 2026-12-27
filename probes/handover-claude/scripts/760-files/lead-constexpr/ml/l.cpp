namespace legacy { enum E { a = 1, b = 1 }; inline int f() { return [](auto x) -> int { return x | b; }(a); } }
#include "orop.h"
int main() { return legacy::f(); }
