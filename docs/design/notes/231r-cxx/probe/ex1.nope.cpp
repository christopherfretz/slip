#include "../head.h"
template <class T> struct O { template <class U> struct I { explicit(sizeof(typename T::Nope) > 0) I(U) {} }; };
O<n::S>::I i{1};
