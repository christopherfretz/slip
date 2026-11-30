#include "side.h"
// WP-106 item 1 (§4.2 rule 6): trailing return type int against long differs.
#ifdef B
auto f(int) -> long;
#else
auto f(int) -> int;
#endif
