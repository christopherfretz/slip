#include "side.h"
// WP-279 (WP-270 SF-1, `dependent_libraries`, digest-kinds §10.9): pragma added
// on side B only. Kept beside `tests/dependent_libraries.rs` because the
// `indeterminate` runner inspects side A only; `tests/dependent_libraries.rs`
// asserts side A clean, side B indeterminate `<order>`, and not equal both ways.
#ifdef B
#pragma comment(lib, "m")
#endif
int f() { return 1; }
