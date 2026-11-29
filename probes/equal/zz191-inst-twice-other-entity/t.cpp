#include "side.h"
namespace n { template <class T> struct S { void f() {} }; }
namespace m { template <class T> struct S { void f() {} }; }
extern template void n::S<int>::f();
#ifdef B
template void m::S<int>::f();
#else
template void n::S<int>::f();
#endif
