namespace acme { template<class T> __attribute__((availability(android, unavailable))) int v = 1; }
int u() { return acme::v<int>; }
