#include "side.h"
// WP-923: `p->A<typename T::X>::~V()` against `U::X`, where `A` does not use its argument: the qualifier names `V` on both sides, but the substitution fails for another parameter.
struct V { int a; ~V() { } };
template <class T> using A = V;
#ifdef B
template<class T, class U> auto f(T* p) -> decltype(p->A<typename U::X>::~V());
#else
template<class T, class U> auto f(T* p) -> decltype(p->A<typename T::X>::~V());
#endif
