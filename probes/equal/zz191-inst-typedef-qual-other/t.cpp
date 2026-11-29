#include "side.h"
namespace n { template <class T> struct S { void f() {} }; }
#ifdef B
typedef n::S<long> SI;
#else
typedef n::S<int> SI;
#endif
template void SI::f();
