#include "side.h"
// §4.3 BuiltinType `BoundMember`: non-static member access against static.
struct M { void h(int); static void s(int); };
#ifdef B
void f(M m) { m.s(0); }
#else
void f(M m) { m.h(0); }
#endif
