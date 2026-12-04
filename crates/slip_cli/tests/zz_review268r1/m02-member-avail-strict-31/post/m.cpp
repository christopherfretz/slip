namespace acme { int a() __attribute__((availability(android, strict, introduced=31))); int a() { return 1; } }
int u() { return acme::a(); }
