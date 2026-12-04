namespace acme __attribute__((reinitializes)) { int a() { return 1; } }
int u() { return acme::a(); }
