#include "cfg.h"
namespace legacy {
#ifdef V2
namespace v2 {
#else
int only1();
#endif
struct Y { int v; };
#ifdef V2
}
#endif
}
