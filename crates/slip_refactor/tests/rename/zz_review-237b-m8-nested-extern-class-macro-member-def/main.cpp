#define INSTF template void S<short>::In::f();
namespace n { template <class T> struct S { struct In { void f() {} }; }; extern template struct S<short>; INSTF }
