#include "side.h"
// WP-279 (WP-270 SF-1, `dependent_libraries`, digest-kinds §10.9): library
// name supplied through a macro (`"m"` vs `"pthread"`); `<order>` is
// indeterminate on both sides, not equal both ways (`tests/dependent_libraries.rs`).
#ifdef B
#define LIB "pthread"
#else
#define LIB "m"
#endif
#pragma comment(lib, LIB)
int f() { return 1; }
