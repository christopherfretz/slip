namespace acme __attribute__((unavailable)) { int a() { return 1; } }
int u() { return acme::a(); }
