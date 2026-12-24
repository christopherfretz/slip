#include "side.h"
// WP-230: `const volatile` and `inline const` variables in braced `extern "C"`
// have external linkage and C language linkage as in clang 19 (`R cv`, `V ic`),
// so redeclaring them in another namespace is one `c_linkage` unit each. The
// unit numbers the namespaces of its declarations (WP-622): no key is added.
namespace a {
extern "C" {
const volatile int cv = 1;
inline const int ic = 2;
}
}
namespace b {
#ifdef B
extern "C" {
extern const volatile int cv;
extern const int ic;
}
#endif
}
