// std: c++20
#include "side.h"
// PR #61 FR1 (SF-3): the deleted k2-default-targ and k2-return-key pairs as a
// differ pair (dependent `__typeof_unqual__(T)` vs `T` in default template
// arguments and function return-type keys, with instantiations for `const int`
// and `const _Atomic int`).
template <class T> using U = __typeof_unqual__(T);
#ifdef B
template <class T, class D = T> struct DefDep { using type = D; };
template <class T, class D = T> void fn_def(T);
template <class T> T h(T);
template <class T> T *hp(T);
template <class T> int caller(T t) { (void)h(t); return 0; }
#else
template <class T, class D = U<T>> struct DefDep { using type = D; };
template <class T, class D = U<T>> void fn_def(T);
template <class T> U<T> h(T);
template <class T> U<T> *hp(T);
template <class T> int caller(T t) { (void)h(t); return 0; }
#endif
DefDep<const int>::type d1 = 0;
DefDep<const _Atomic int>::type d2 = 0;
using R1 = decltype(hp<const int>(0));
using R2 = decltype(h(static_cast<const _Atomic int>(0)));
int c1 = caller(static_cast<const int>(0));
