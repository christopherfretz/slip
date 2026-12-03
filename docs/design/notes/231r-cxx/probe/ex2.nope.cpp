#include "../head.h"
template <class T> struct O { template <class U> struct I { I(U) {} }; template <class U> explicit(sizeof(typename T::Nope) > 0) I(U) -> I<U>; };
O<n::S>::I i{1};
