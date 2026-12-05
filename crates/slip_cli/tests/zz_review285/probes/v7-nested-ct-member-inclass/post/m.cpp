namespace acme { template<class T> struct O { template<class U> struct I { __attribute__((availability(android, unavailable))) int a() { return 1; } }; }; }
int u() { return acme::O<int>::I<int>().a(); }
