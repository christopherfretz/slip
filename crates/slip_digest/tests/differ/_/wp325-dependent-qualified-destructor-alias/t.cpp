// std: c++17
#include "side.h"
// WP-325, spec/digest.md §2.4 and Kiln §18.4 (WP-4668, WP-4721):
// `T::~First` resolves only at instantiation. The specialisation's
// companion Type row binds the alias while both spellings select
// `Impl::~Impl()`.
struct Impl { ~Impl() {} using First = Impl; using Second = Impl; };
#ifdef B
template<class T> void k(T *p) { p->T::~Second(); }
#else
template<class T> void k(T *p) { p->T::~First(); }
#endif
void use(Impl *p) { k(p); }
