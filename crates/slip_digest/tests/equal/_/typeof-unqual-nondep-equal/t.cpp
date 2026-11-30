#include "side.h"
// WP-106 FR1 (R03): non-dependent __typeof_unqual__(const int) equals int and is determinate.
#ifdef B
int v;
#else
__typeof_unqual__(const int) v;
#endif
