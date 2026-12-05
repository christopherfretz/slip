namespace acme { template<class T> struct X { int x = 1; }; template<> struct __attribute__((availability(android, unavailable))) X<int> { int x = 1; }; }
int u() { return acme::X<int>().x; }
