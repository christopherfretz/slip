#include "side.h"
// WP-212: auto NTTP distinguishing throwing vs noexcept function pointer (C++17+).
#ifdef B
void f(int) noexcept {}
#else
void f(int) {}
#endif
template <auto p> int ei() { return 0; }
template int ei<&f>();
