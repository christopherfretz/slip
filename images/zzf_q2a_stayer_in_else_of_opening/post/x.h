#include "cfg.h"
namespace legacy {
#ifdef V2
namespace v2 { struct Y2 { int v; };
#else
struct S { int v; };
#endif
struct Y { int v; };
#ifdef V2
}
#endif
}
