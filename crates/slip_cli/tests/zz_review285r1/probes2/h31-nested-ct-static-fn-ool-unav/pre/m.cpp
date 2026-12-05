namespace legacy { template<class T> struct O { template<class U> struct I { static int a(); }; }; template<class T> template<class U>  int O<T>::I<U>::a() { return 1; } }
int u() { return legacy::O<int>::I<int>::a(); }
