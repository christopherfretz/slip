namespace n { template <class T> struct S { void f(); }; extern template struct S<short>; template <class T> void S<T>::f() {} }
