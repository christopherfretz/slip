#include "cfg.h"
namespace legacy {
ABSL_NAMESPACE_BEGIN
struct Y { int v; };
#if V == 2
int only2();
#endif
ABSL_NAMESPACE_END
struct Z { int v; };
}
