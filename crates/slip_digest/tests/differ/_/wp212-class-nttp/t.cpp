#include "side.h"
// WP-212: class-type NTTP holding a function pointer: f<int> vs f(int).
template <class U> void f(U) {}
#ifdef B
void f(int) {}
#endif
struct Box { void (*p)(int); };
template <Box b> int ei() { return 0; }
template int ei<Box{f}>();
