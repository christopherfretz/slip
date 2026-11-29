#include "side.h"
int h(int) noexcept;
template <class T> int h(T);
#ifdef B
void f() noexcept(noexcept(h(static_cast<__typeof_unqual__(_Atomic int)>(0))));
#else
void f() noexcept(noexcept(h(static_cast<_Atomic int>(0))));
#endif
#ifdef PROOF
#ifdef B
static_assert(noexcept(f()));
#else
static_assert(!noexcept(f()));
#endif
#endif
