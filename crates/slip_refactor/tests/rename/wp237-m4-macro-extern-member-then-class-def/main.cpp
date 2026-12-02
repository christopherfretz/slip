#define EXTF extern template void S<short>::f();
namespace n { template <class T> struct S { void f() {} }; EXTF template struct S<short>; }
