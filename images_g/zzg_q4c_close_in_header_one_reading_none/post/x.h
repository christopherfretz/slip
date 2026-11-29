namespace legacy {
struct A { int v; };
namespace v2 {
struct Y { int v; };
#ifdef EARLY
}
#else
#include "close.h"
#endif
struct Z { int v; };
}
