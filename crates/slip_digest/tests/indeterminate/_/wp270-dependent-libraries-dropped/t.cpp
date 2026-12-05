#include "side.h"
// WP-270 round 2 (`dependent_libraries`, digest-kinds §10.9): side B drops
// the pragma. On ELF clang writes the list into `.deplibs` and lld links
// `libm` for side A only, so the pair links differently although no
// declaration changed: side A's `<order>` is indeterminate, never equal
// (`tests/dependent_libraries.rs` judges the pair both ways round).
#ifndef B
#pragma comment(lib, "m")
#endif
int f() { return 1; }
