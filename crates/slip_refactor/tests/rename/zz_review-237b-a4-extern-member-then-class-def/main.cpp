namespace n { template <class T> struct S { void f() {} }; extern template void S<short>::f(); template struct S<short>; }
