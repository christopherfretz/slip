#include "side.h"
// digest-kinds §5.6 (WP-622): a default argument of a declaration at block scope is the block's, not the function's, though the namespace around it is one that declares the function.
#ifdef B
#define V 8
#else
#define V 7
#endif
extern "C" int c(int v) { return v; }
namespace y { extern "C" { int g() { int c(int = V); return c(1); } } }
