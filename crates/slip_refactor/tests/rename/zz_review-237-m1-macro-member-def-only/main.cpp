#define INSTF template void S<short>::f();
namespace n { template <class T> struct S { void f() {} }; INSTF }
