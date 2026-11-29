#include "side.h"
#ifdef B
auto l = [](__typeof_unqual__(_Atomic int) x) {};
#else
auto l = [](_Atomic int x) {};
#endif
#ifdef PROOF
#ifdef B
static_assert(__is_same(decltype(&decltype(l)::operator()), void (decltype(l)::*)(int) const));
#else
static_assert(__is_same(decltype(&decltype(l)::operator()), void (decltype(l)::*)(_Atomic int) const));
#endif
#endif
