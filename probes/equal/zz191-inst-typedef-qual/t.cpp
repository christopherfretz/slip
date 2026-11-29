#include "side.h"
namespace n { template <class T> struct S { void f() {} }; }
typedef n::S<int> SI;
#ifdef B
template void SI::f();
#else
template void n::S<int>::f();
#endif
