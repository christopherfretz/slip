namespace acme { template<class T> struct X { __attribute__((availability(android, unavailable))) int a() { return 1; } }; }
int u() { return acme::X<int>().a(); }
