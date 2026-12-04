// std: c++20
#include "head.h"
template <class T> struct G3 { G3(T) {} };
template <class T, class = void_t<typename T::X>> using GA3 = G3<T>;
template <class U> requires (sizeof(GA3{U{}}) > 0) struct RQ {};
RQ<n::S> rq;
