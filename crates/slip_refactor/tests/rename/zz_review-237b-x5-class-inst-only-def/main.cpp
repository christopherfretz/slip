namespace n { template <class T> struct S { void f(); }; template <class T> void S<T>::f() {} template struct S<short>; }
