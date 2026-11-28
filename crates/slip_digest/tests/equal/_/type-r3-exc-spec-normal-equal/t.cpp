#include "side.h"
// WP-106 item 1 (§4.2 rule 3): noexcept(true) normalises to Nothrow.
#ifdef B
void (*v)() noexcept;
#else
void (*v)() noexcept(true);
#endif
