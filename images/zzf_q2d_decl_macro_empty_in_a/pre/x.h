#include "cfg.h"
#ifdef V2
#define DECL struct Y { int v; };
#else
#define DECL
#endif
namespace legacy {
struct S { int v; };
NS_OPEN
DECL
NS_CLOSE
struct T { int v; };
}
