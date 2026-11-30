#include "side.h"
// WP-106 FR2 (WA3 / n27 / Kiln WP-3735): non-dependent __typeof_unqual__(address_space(1) int) refused until Kiln WP-3735 strips address spaces.
__typeof_unqual__(__attribute__((address_space(1))) int) *v;
