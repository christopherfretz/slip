namespace acme __attribute__((try_acquire_capability(true))) { int a() { return 1; } }
int u() { return acme::a(); }
