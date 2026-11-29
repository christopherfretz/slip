#include "side.h"
namespace n { template <class T> struct S { void f() {} }; }
#ifdef B
namespace n { extern template void S<int>::f(); }
template void n::S<int>::f();
#else
extern template void n::S<int>::f();
namespace n { template void S<int>::f(); }
#endif
