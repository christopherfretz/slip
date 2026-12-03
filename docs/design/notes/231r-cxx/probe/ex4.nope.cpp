#include "../head.h"
template <class T> struct O { template <class U> struct I { template <class V, class = void_t<typename T::Nope, V>> I(U, V) {} }; };
O<n::S>::I i{1, 2};
