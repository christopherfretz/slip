namespace legacy {
struct A { int v; };
#ifdef V2
#include "open.h"
#endif
struct Y { int v; };
int w();
#ifdef V2
}
#endif
struct Z { int v; };
}
