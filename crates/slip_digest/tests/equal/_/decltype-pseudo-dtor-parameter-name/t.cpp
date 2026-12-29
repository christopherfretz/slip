#include "side.h"
// WP-923: the qualifier of a destructor name in a signature is compared by the parameter it names, not by the text.
#ifdef B
template<class P, class Q> auto f(P* p) -> decltype(p->P::~P());
#else
template<class T, class U> auto f(T* p) -> decltype(p->T::~T());
#endif
