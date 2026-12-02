namespace n { template <class T> struct S { void f() {} }; extern template struct S<short>; extern template void S<short>::f(); }
