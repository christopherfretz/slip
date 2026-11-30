#include "side.h"
// WP-106 item 1 (§4.2 rule 3): noexcept(true) against noexcept(false) differ.
#ifdef B
void (*v)() noexcept(false);
#else
void (*v)() noexcept(true);
#endif
