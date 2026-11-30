// std: c++20
#include "side.h"
template<class T> struct O { template<int v> requires (v > 0) struct In; struct S { template<int v> requires (v > 0) friend struct In; }; }; O<int>::S s;
