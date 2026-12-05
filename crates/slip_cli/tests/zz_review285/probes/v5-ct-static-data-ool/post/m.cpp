namespace acme { template<class T> struct X { static int v; }; template<class T> __attribute__((availability(android, unavailable))) int X<T>::v = 1; }
int u() { return acme::X<int>::v; }
