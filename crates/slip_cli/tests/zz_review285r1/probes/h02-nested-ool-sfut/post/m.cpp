namespace acme { template<class T> struct O { template<class U> struct I { int a(); }; }; template<class T> template<class U> __attribute__((availability(android, strict, introduced=31))) int O<T>::I<U>::a() { return 1; } }
int u() { return acme::O<int>::I<int>().a(); }
