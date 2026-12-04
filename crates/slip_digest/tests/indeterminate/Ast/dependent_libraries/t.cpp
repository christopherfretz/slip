#include "side.h"
// §10.9 Ast `dependent_libraries` (unsupported): a library the translation
// unit asks the linker for, the same on both sides. No declaration holds
// it, so `<order>` is indeterminate (WP-270 round 2).
#pragma comment(lib, "m")
int f() { return 1; }
