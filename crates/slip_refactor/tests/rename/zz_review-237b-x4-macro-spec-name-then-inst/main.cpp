#define F f
namespace n { template <class T> struct S { void f() {} }; template <> void S<int>::F() {} template void S<int>::f(); }
