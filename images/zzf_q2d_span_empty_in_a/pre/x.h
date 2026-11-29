#include "cfg.h"
namespace legacy {
struct S { int v; };
NS_OPEN
#ifdef V2
struct Y { int v; };
#endif
NS_CLOSE
struct T { int v; };
}
