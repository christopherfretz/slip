#include "side.h"
// WP-212: auto NTTP with return-type-overloaded function templates.
template <class U> void f(U) {}
template <class U> int f(U) { return 0; }
template <auto p> int ei() { return 0; }
#ifdef B
template int ei<static_cast<int (*)(int)>(&f<int>)>();
#else
template int ei<static_cast<void (*)(int)>(&f<int>)>();
#endif
