#include "side.h"
// WP-279 (WP-270 SF-1, `dependent_libraries`, digest-kinds §10.9): duplicate
// pragma on side B; `<order>` is indeterminate on both sides, not equal both
// ways (`tests/dependent_libraries.rs`).
#pragma comment(lib, "m")
#ifdef B
#pragma comment(lib, "m")
#endif
int f() { return 1; }
