#include "side.h"
// WP-212: auto NTTP naming functions of different signatures: &f(int) vs &f(long).
#ifdef B
void f(long) {}
#else
void f(int) {}
#endif
template <auto p> int ei() { return 0; }
template int ei<&f>();
