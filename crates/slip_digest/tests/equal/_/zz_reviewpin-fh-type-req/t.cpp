// std: c++20
#include "side.h"
template<class T> struct O { template<class U> requires (sizeof(U) > 0) struct In; template<class V> struct S { template<class U> requires (sizeof(U) > 0) friend struct In; }; }; O<int>::S<long> s;
