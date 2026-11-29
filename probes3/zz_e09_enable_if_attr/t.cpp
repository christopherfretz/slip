#include "side.h"
int f(long) { return 0; }
#ifdef B
int f(int) __attribute__((enable_if(__is_same(__typeof_unqual__(_Atomic int), int), ""))) { return 1; }
#else
int f(int) __attribute__((enable_if(false, ""))) { return 1; }
#endif
int use() { return f(0); }
#ifdef PROOF
#ifdef B
constexpr int g(long) { return 0; } constexpr int g(int) __attribute__((enable_if(__is_same(__typeof_unqual__(_Atomic int), int), ""))) { return 1; } static_assert(g(0) == 1);
#else
constexpr int g(long) { return 0; } constexpr int g(int) __attribute__((enable_if(false, ""))) { return 1; } static_assert(g(0) == 0);
#endif
#endif
