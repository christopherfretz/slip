#include "side.h"
// WP-230: a `const` array in braced `extern "C"` has internal linkage as in
// clang 19 (`_ZN1aL1yE`, `_ZN1bL1yE`), so two namespaces hold two distinct
// units rather than one `c_linkage` key.
namespace a { extern "C" { const int y[2] = {1, 2}; } }
#ifdef B
namespace b { extern "C" { const int y[2] = {1, 2}; } }
#endif
