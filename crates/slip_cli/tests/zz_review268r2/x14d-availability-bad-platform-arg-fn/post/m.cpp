namespace acme { __attribute__((availability(1))) int a() { return 1; } }
int u() { return acme::a(); }
