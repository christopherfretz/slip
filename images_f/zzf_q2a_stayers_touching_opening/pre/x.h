#include "cfg.h"
namespace legacy {
struct S { int v; };
#ifdef V2
namespace v2 {
#endif
struct Y { int v; };
#ifdef V2
}
#endif
struct T { int v; };
}
