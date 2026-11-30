#include "side.h"
// WP-212: internal-linkage static vs anonymous-namespace variable & function as NTTP.
#ifdef B
namespace { int x = 1; void f(int) {} }
#else
static int x = 1;
static void f(int) {}
#endif
template <int& r, void (*p)(int)> int ei() { return 0; }
template int ei<x, &f>();
