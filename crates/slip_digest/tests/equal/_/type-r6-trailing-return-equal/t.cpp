#include "side.h"
// WP-106 item 1 (§4.2 rule 6): trailing return type is spelling.
#ifdef B
int f(int);
#else
auto f(int) -> int;
#endif
