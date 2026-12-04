namespace acme { extern int v __attribute__((availability(android, unavailable))); int v = 1; }
int u() { return acme::v; }
