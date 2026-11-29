#include "side.h"
namespace n { template <class T> struct S { void f() {} }; }
namespace m { template <class T> struct S { void f() {} }; }
#ifdef B
extern template void m::S<int>::f();
template void n::S<int>::f();
#else
extern template void n::S<int>::f();
template void m::S<int>::f();
#endif
