namespace acme __attribute__((objc_root_class)) { int a() { return 1; } }
int u() { return acme::a(); }
