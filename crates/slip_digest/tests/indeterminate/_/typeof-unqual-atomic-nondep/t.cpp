#include "side.h"
// WP-106 FR2 (WA3 / n25 / Kiln WP-3735): non-dependent __typeof_unqual__(_Atomic int) refused until Kiln WP-3735 strips _Atomic.
__typeof_unqual__(_Atomic int) *v;
