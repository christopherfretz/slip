#include "side.h"
// WP-279 (WP-270 SF-1, `dependent_libraries`, digest-kinds §10.9): two pragmas
// reordered between sides (`"m", "pthread"` vs `"pthread", "m"`); `<order>` is
// indeterminate on both sides, not equal both ways (`tests/dependent_libraries.rs`).
#ifdef B
#pragma comment(lib, "pthread")
#pragma comment(lib, "m")
#else
#pragma comment(lib, "m")
#pragma comment(lib, "pthread")
#endif
int f() { return 1; }
