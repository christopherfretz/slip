namespace acme __attribute__((visibility("default"))) { int f() { return 1; } }
int u() { return acme::f(); }
