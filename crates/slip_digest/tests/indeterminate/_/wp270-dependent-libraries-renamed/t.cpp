#include "side.h"
// WP-270 round 2 (`dependent_libraries`, digest-kinds §10.9): side B asks
// for another library under the same pragma, so the pair links against
// `libm` on side A and `libpthread` on side B although no declaration
// changed: `<order>` is indeterminate on both sides, never equal
// (`tests/dependent_libraries.rs`).
#ifdef B
#pragma comment(lib, "pthread")
#else
#pragma comment(lib, "m")
#endif
int f() { return 1; }
