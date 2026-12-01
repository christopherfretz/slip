#include "side.h"
// WP-230: a `const` variable first declared in braced `extern "C"` without
// `extern` has internal linkage even when a later redeclaration writes
// `extern`, as in clang 19 (`_ZN1aL1yE`, `_ZN1bL1yE`).
namespace a { extern "C" { const int y = 1; extern const int y; } }
#ifdef B
namespace b { extern "C" { const int y = 1; extern const int y; } }
#endif
