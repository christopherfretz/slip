#include "cfg.h"
namespace legacy {
#ifdef V2
namespace v2 {
int only2();
#endif
struct Y { int v; };
#ifdef V2
}
#endif
}
