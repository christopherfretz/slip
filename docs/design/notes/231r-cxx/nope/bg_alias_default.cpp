#include "../head.h"
template <class T> struct G3 { G3(T) {} };
template <class T, class = void_t<typename T::Nope>> using GA3 = G3<T>;
GA3 ga{n::S{}};
