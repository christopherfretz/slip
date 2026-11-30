#include "side.h"
// WP-106 item 1 (§4.2 rule 3): noexcept(false) normalises to None.
#ifdef B
void f();
#else
void f() noexcept(false);
#endif
