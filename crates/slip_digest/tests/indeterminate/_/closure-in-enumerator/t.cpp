// std: c++20
#include "side.h"
// Kiln WP-4405 puts the closure in the enum's enclosing namespace.
// The enum is determinate, and `a` still refuses: its closure has no
// owner with a numbering stream (digest-kinds §10.4).
enum E { a = [] { return 1; }() };
