namespace acme __attribute__((unavailable("x"))) { int a() { return 1; } }
int u() { return acme::a(); }
