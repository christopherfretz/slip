// std: c++20
#include "side.h"
template<class V> struct S { template<int v> requires (v > 0) friend struct In; }; template<int v> requires (v > 0) struct In; S<long> s;
