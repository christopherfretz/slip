// std: c++20
#include "side.h"
template<class T> struct O { template<int v> requires (v > 0) struct In; template<class V> struct S { template<int v> requires (v > 0) friend struct O::In; }; }; O<int>::S<long> s;
