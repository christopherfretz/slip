// std: c++20
#include "head.h"
template <class T> struct G3 { G3(T) {} };
template <class T, class = void_t<typename T::X>> using GA3 = G3<T>;
template <class U> struct Arg {};
template <class U, template <decltype(GA3{U{}}) *> class TT> struct TW {};
template <G3<n::S> *> struct Ar2 {};
TW<n::S, Ar2> tw;
