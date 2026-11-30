#include "side.h"
// WP-212 equal control: redeclaration order (first decl vs definition) gives the same referent key.
void f(int);
template <void (*p)(int)> int ei() { return 0; }
#ifdef B
void f(int) {}
template int ei<f>();
#else
template int ei<f>();
void f(int) {}
#endif
