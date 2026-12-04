#include "side.h"
// WP-279 (WP-270 SF-1, `dependent_libraries`, digest-kinds §10.9): `_Pragma`
// expanding `#pragma comment(lib, "m")` through a macro on side A, dropped on
// side B; not equal both ways (`tests/dependent_libraries.rs`).
#define LINK(x) _Pragma("comment(lib, \"m\")")
#ifndef B
LINK(m)
#endif
int f() { return 1; }
