// std: c++26
#include "side.h"
// The lookup of an operand of `^^` is not that of the name without it: a function
// hides a namespace (Kiln WP-5560 marks the row). What is reflected is written.
namespace q { namespace n { extern int x; } }
#ifdef B
namespace r { int n(); }
#else
namespace r { namespace n = q::n; }
#endif
consteval bool f() { return ^^r::n == ^^q::n; }
