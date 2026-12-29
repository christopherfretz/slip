#include "side.h"
// §4.4, F5 (WP-036): `decltype(p->T::~T())` against `decltype(p->~T())` in a signature. The two destroy the same type, which is what the profile has: `differ/_/spelling-pseudo-destructor-qualified-type-signature` is the pair with another type. The qualifier's own text is compared nowhere. Side A was indeterminate (`spelling/pseudo-destructor-qualifier`, WP-041 fix round 3) while the front end kept only that the name was qualified; it keeps the qualifier now (WP-953).

#ifdef B
template<class T, class U> auto f(T* p) -> decltype(p->~T());
#else
template<class T, class U> auto f(T* p) -> decltype(p->T::~T());
#endif
