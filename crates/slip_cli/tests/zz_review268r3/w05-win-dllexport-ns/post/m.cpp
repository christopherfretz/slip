namespace acme __attribute__((dllexport)) { int a() { return 1; } }
int u() { return acme::a(); }
