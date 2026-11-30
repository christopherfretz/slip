// std: c++20
#include "side.h"
struct O { template<int v> requires (v > 0) struct In; template<class V> struct S { template<int v> requires (v > 0) friend struct In; }; }; O::S<long> s;
