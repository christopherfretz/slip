#include "side.h"
// WP-923: `decltype(p->T::~T())` against `decltype(p->U::~T())`: the qualifier alone differs.
#ifdef B
template<class T, class U> auto f(T* p) -> decltype(p->U::~T());
#else
template<class T, class U> auto f(T* p) -> decltype(p->T::~T());
#endif
