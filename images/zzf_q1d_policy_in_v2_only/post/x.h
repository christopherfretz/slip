#include "cfg.h"
namespace legacy {
ABSL_NAMESPACE_BEGIN
struct Y { int v; };
#if V == 2
struct Only2 { int v; };
#endif
ABSL_NAMESPACE_END
struct Z { int v; };
}
