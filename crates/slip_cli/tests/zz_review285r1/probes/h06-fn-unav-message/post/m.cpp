namespace acme { __attribute__((availability(android, unavailable, message="gone"))) int a() { return 1; } }
int u() { return acme::a(); }
