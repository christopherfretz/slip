#include "side.h"
// WP-279 (WP-270 SF-1, `dependent_libraries`, digest-kinds §10.9): pragma in
// an included header on both sides; `<order>` is indeterminate on both sides
// and the pair is never equal (`tests/dependent_libraries.rs`).
#include "lib.h"
int f() { return 1; }
