namespace legacy {
struct A { int v; };
#ifdef V2
#include "open.h"
#else
namespace v2 {
#endif
struct Y { int v; };
int w();
}
struct Z { int v; };
}
