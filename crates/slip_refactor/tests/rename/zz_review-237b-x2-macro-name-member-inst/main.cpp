#define F f
namespace n { template <class T> struct S { void f() {} }; extern template struct S<short>; template void S<short>::F(); }
