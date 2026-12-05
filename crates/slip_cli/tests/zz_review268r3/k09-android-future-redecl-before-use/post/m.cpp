namespace acme { int a(); int a() __attribute__((availability(android, introduced=31))); }
int u() { return acme::a(); }
