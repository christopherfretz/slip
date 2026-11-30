#include "side.h"
// WP-106 item 4: Nns in Elaborated is spelling, not written.
namespace n { struct S {}; } using n::S;
#ifdef B
S v;
#else
n::S v;
#endif
