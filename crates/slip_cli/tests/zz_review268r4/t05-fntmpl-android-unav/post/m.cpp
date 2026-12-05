namespace acme { template<class T> __attribute__((availability(android, unavailable))) int a() { return 1; } }
int u() { return acme::a<int>(); }
