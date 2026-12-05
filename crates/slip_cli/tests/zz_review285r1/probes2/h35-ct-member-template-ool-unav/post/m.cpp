namespace acme { template<class T> struct X { template<class U> int a(); }; template<class T> template<class U> __attribute__((availability(android, unavailable))) int X<T>::a() { return 1; } }
int u() { return acme::X<int>().a<int>(); }
