#include "side.h"
// WP-270 round 2 (`dependent_libraries`, digest-kinds §10.9): the control.
// No `#pragma comment(lib, ...)` on either side, so the list is empty, no
// unit is indeterminate, and a pair that differs only in spacing is equal
// as before (`tests/dependent_libraries.rs` also asserts no cause).
#ifdef B
int  f()  { return  1; }
#else
int f() { return 1; }
#endif
