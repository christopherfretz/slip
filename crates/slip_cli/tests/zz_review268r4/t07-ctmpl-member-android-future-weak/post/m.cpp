namespace acme { template<class T> struct X { __attribute__((availability(android, introduced=31))) static int a(); }; }
int u() { return acme::X<int>::a(); }
