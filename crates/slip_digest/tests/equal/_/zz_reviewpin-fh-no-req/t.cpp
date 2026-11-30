// std: c++20
#include "side.h"
template<class T> struct O { template<int v> struct In; template<class V> struct S { template<int v> friend struct In; }; }; O<int>::S<long> s;
