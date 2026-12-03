#include "../head.h"
template <class T> struct D { template <class U, class = void_t<typename U::X>> D(T, U) {} D(int, n::S) {} };
D d{1, n::S{}};
