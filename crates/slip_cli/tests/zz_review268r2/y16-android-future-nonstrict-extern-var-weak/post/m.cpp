namespace acme { extern int v __attribute__((availability(android, introduced=31))); }
int u() { return acme::v; }
