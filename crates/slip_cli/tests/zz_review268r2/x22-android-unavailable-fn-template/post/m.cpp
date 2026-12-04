namespace acme { template <class T> T a() __attribute__((availability(android, unavailable))); template <class T> T a() { return 1; } }
int u() { return acme::a<int>(); }
