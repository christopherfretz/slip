#include "side.h"
// WP-279 (WP-270 SF-1, `dependent_libraries`, digest-kinds §10.9): pragma
// dropped inside an included header on side B; `<order>` is indeterminate on
// side A and the pair is not equal both ways (`tests/dependent_libraries.rs`).
#include "lib.h"
int f() { return 1; }
