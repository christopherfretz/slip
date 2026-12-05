namespace acme __attribute__((availability(android, introduced=31))) { int a(); }
int u() { return acme::a(); }
