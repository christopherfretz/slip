#include "side.h"
// WP-212 equal control: same referent with &f vs f spelling.
void f(int) {}
struct C { void m(int) {} };
int x = 1;
struct Box { void (*p)(int); };
template <void (*p)(int)> int ei_fn() { return 0; }
template <void (C::*p)(int)> int ei_mem() { return 0; }
template <int& r> int ei_var() { return 0; }
template <Box b> int ei_box() { return 0; }
#ifdef B
template int ei_fn<&f>();
template int ei_mem<&C::m>();
template int ei_var<x>();
template int ei_box<Box{&f}>();
#else
template int ei_fn<f>();
template int ei_mem<&C::m>();
template int ei_var<x>();
template int ei_box<Box{f}>();
#endif
