namespace n { template <class T> struct S { template <class U> void f(U) {} }; template struct S<short>; template void S<short>::f(int); }
