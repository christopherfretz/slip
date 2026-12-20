#include "side.h"
// WP-475, digest §4.3 and digest-kinds §11.4. The instantiated default
// contributes its closure to this member specialisation's numbering.
template <class T> struct S { int f(int a = [] { return 1; }()) { return a; } };
int x = S<int>().f();
