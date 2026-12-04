#include "side.h"
// WP-279 (WP-270 SF-1, `dependent_libraries`, digest-kinds §10.9): control
// with `#pragma comment(lib, "m")` inside `#if 0`. The preprocessor skips it,
// `dependent_libraries` is empty on both sides, and spacing-only difference is
// equal (`tests/dependent_libraries.rs` also asserts no cause).
#if 0
#pragma comment(lib, "m")
#endif
#ifdef B
int  f()  { return 1; }
#else
int f() { return 1; }
#endif
