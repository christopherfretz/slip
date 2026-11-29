#include "cfg.h"
namespace legacy {
#ifdef V2
namespace v2 {
namespace d { struct Dd { int v; }; }
int only2();
#endif
struct Y { int v; };
#ifdef V2
}
#endif
struct T { int v; };
}
