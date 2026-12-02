namespace n { template <class T> struct S { static int v; }; template <class T> int S<T>::v = 0; extern template struct S<short>; template int S<short>::v; }
