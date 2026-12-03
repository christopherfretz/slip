#include "../head.h"
template <class T, class U> struct G5 { G5(T, U, void *) {} };
template <class T, class U> G5(T, U, void_t<typename T::Nope> *) -> G5<T, U>;
template <class U> using GA5 = G5<n::S, U>;
GA5 g{n::S{}, 1, nullptr};
