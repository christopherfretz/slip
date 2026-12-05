namespace acme { __attribute__((availability(ios, introduced=10))) __attribute__((availability(android, unavailable))) int a() { return 1; } }
int u() { return acme::a(); }
